//! device conversion is playback-only, analysis always receives the original PCM
use crate::recording::Recording;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

pub struct PlaybackCursor {
    audio: Arc<Recording>,
    position: f64,
}

impl PlaybackCursor {
    pub fn new(audio: Arc<Recording>) -> Result<Self, String> {
        audio.validate().map_err(|e| e.to_string())?;
        Ok(Self {
            audio,
            position: 0.,
        })
    }

    fn frames(&self) -> u64 {
        (self.audio.samples.len() / usize::from(self.audio.channels)) as u64
    }
    pub fn frame(&self) -> u64 {
        (self.position.floor() as u64).min(self.frames())
    }
    pub fn finished(&self) -> bool {
        self.position >= self.frames() as f64
    }
    pub fn seek(&mut self, frame: u64) {
        self.position = frame.min(self.frames()) as f64;
    }

    pub fn render<T: cpal::Sample + cpal::FromSample<f32>>(
        &mut self,
        output: &mut [T],
        rate: u32,
        channels: u16,
    ) -> Result<(), String> {
        if rate == 0 || channels == 0 || !output.len().is_multiple_of(usize::from(channels)) {
            return Err("invalid playback frame configuration".into());
        }
        let source_channels = usize::from(self.audio.channels);
        let source_frames = self.frames() as usize;
        let step = f64::from(self.audio.sample_rate) / f64::from(rate);
        for frame in output.chunks_exact_mut(usize::from(channels)) {
            if self.finished() {
                frame.fill(T::from_sample(0.));
                continue;
            }
            let first = self.position.floor() as usize;
            let second = (first + 1).min(source_frames - 1);
            let fraction = (self.position - first as f64) as f32;
            let sample = |source_frame, channel| {
                let offset = source_frame * source_channels;
                if source_channels == usize::from(channels) {
                    self.audio.samples[offset + channel]
                } else {
                    self.audio.samples[offset..offset + source_channels]
                        .iter()
                        .sum::<f32>()
                        / source_channels as f32
                }
            };
            for (channel, target) in frame.iter_mut().enumerate() {
                let a = sample(first, channel);
                let b = sample(second, channel);
                *target = T::from_sample((a + (b - a) * fraction).clamp(-1., 1.));
            }
            self.position = (self.position + step).min(source_frames as f64);
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct PlaybackStatus {
    pub opening: bool,
    pub opened: bool,
    pub playing: bool,
    pub position_seconds: f64,
    pub duration_seconds: f64,
    pub error: Option<String>,
}

struct Control {
    // a generation prevents an EOF callback from undoing a newer play or seek action
    command: AtomicU64,
    seek: AtomicU64,
    position: AtomicU64,
    opened: AtomicBool,
    buffer_failed: AtomicBool,
    closed: AtomicBool,
    error: Mutex<Option<String>>,
}

impl Control {
    fn new(position: u64) -> Self {
        Self {
            command: AtomicU64::new(0),
            seek: AtomicU64::new(u64::MAX),
            position: AtomicU64::new(position),
            opened: AtomicBool::new(false),
            buffer_failed: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            error: Mutex::new(None),
        }
    }
    fn fail(&self, error: String) {
        *self.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(error);
        self.command.fetch_and(!1, Ordering::AcqRel);
    }
    fn playing(&self) -> bool {
        self.command.load(Ordering::Acquire) & 1 != 0
    }
    fn finish(&self, command: u64) {
        let _ = self.command.compare_exchange(
            command,
            command & !1,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }
    fn update(&self, playing: Option<bool>) {
        let _ = self
            .command
            .try_update(Ordering::AcqRel, Ordering::Acquire, |old| {
                Some((old.wrapping_add(2) & !1) | u64::from(playing.unwrap_or(old & 1 != 0)))
            });
    }
}

pub struct Playback {
    audio: Arc<Recording>,
    control: Arc<Control>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Playback {
    /// constructing a player never discovers or opens an audio device
    pub fn new(audio: Arc<Recording>) -> Result<Self, String> {
        audio.validate().map_err(|e| e.to_string())?;
        Ok(Self {
            audio,
            control: Arc::new(Control::new(0)),
            thread: None,
        })
    }

    fn frames(&self) -> u64 {
        (self.audio.samples.len() / usize::from(self.audio.channels)) as u64
    }

    /// only an explicit user play action may open output
    pub fn play(&mut self) -> Result<(), String> {
        if self.status().error.is_some() {
            self.release_output();
        }
        if self
            .thread
            .as_ref()
            .is_some_and(|thread| thread.is_finished())
        {
            self.thread.take();
        }
        if self.status().position_seconds >= self.status().duration_seconds - 0.1 {
            self.seek_seconds(0.);
        }
        *self.control.error.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.control.update(Some(true));
        if self.thread.is_none() {
            let audio = Arc::clone(&self.audio);
            let control = Arc::clone(&self.control);
            self.thread = Some(
                thread::Builder::new()
                    .name("pitchee-playback".into())
                    .spawn(move || {
                        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            run(audio, &control)
                        }))
                        .unwrap_or_else(|_| Err("audio output worker stopped unexpectedly".into()));
                        if let Err(error) = result {
                            control.fail(error);
                        }
                        control.opened.store(false, Ordering::Release);
                    })
                    .map_err(|e| {
                        self.control.fail(e.to_string());
                        e.to_string()
                    })?,
            );
        }
        Ok(())
    }

    pub fn pause(&self) {
        self.control.update(Some(false));
    }

    /// release on navigation, a later play uses separate control state from the detached owner
    pub fn release_output(&mut self) {
        let pending = self.control.seek.load(Ordering::Acquire);
        let position = if pending == u64::MAX {
            self.control.position.load(Ordering::Acquire)
        } else {
            pending
        };
        self.pause();
        self.control.closed.store(true, Ordering::Release);
        self.control = Arc::new(Control::new(position));
        self.thread.take();
    }
    pub fn seek_seconds(&self, seconds: f64) {
        if !seconds.is_finite() {
            return;
        }
        let frame = (seconds.max(0.) * f64::from(self.audio.sample_rate)) as u64;
        self.control
            .seek
            .store(frame.min(self.frames()), Ordering::Release);
        self.control.update(None);
    }
    pub fn status(&self) -> PlaybackStatus {
        let pending = self.control.seek.load(Ordering::Acquire);
        let frame = if pending == u64::MAX {
            self.control.position.load(Ordering::Acquire)
        } else {
            pending
        };
        PlaybackStatus {
            opening: self
                .thread
                .as_ref()
                .is_some_and(|thread| !thread.is_finished())
                && !self.control.opened.load(Ordering::Acquire),
            opened: self.control.opened.load(Ordering::Acquire),
            playing: self.control.playing(),
            position_seconds: frame as f64 / f64::from(self.audio.sample_rate),
            duration_seconds: self.frames() as f64 / f64::from(self.audio.sample_rate),
            error: self
                .control
                .error
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
        }
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.pause();
        self.control.closed.store(true, Ordering::Release);
    }
}

fn stream<T: cpal::SizedSample + cpal::FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    audio: Arc<Recording>,
    control: &Arc<Control>,
) -> Result<cpal::Stream, String> {
    let mut cursor = PlaybackCursor::new(audio)?;
    let state = Arc::clone(control);
    let errors = Arc::clone(control);
    let rate = config.sample_rate.0;
    let channels = config.channels;
    device
        .build_output_stream(
            config,
            move |output: &mut [T], _| {
                let seek = state.seek.swap(u64::MAX, Ordering::AcqRel);
                if seek != u64::MAX {
                    cursor.seek(seek);
                }
                let command = state.command.load(Ordering::Acquire);
                if command & 1 == 0 || state.closed.load(Ordering::Acquire) {
                    output.fill(T::from_sample(0.));
                } else if cursor.render(output, rate, channels).is_err() {
                    output.fill(T::from_sample(0.));
                    state.buffer_failed.store(true, Ordering::Release);
                    state.command.fetch_and(!1, Ordering::AcqRel);
                }
                state.position.store(cursor.frame(), Ordering::Release);
                if cursor.finished() {
                    state.finish(command);
                }
            },
            move |error| errors.fail(error.to_string()),
            None,
        )
        .map_err(|e| e.to_string())
}

fn run(audio: Arc<Recording>, control: &Arc<Control>) -> Result<(), String> {
    if control.closed.load(Ordering::Acquire) {
        return Ok(());
    }
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no default audio output is available")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    if config.channels == 0 || config.sample_rate.0 == 0 {
        return Err("invalid audio output configuration".into());
    }
    // the stream is created, controlled and dropped on this thread, never moved to GPUI
    let stream = match format {
        cpal::SampleFormat::F32 => stream::<f32>(&device, &config, audio, control),
        cpal::SampleFormat::I16 => stream::<i16>(&device, &config, audio, control),
        cpal::SampleFormat::U16 => stream::<u16>(&device, &config, audio, control),
        _ => return Err("audio output sample format is unsupported".into()),
    }?;
    control.opened.store(true, Ordering::Release);
    let mut playing = false;
    while !control.closed.load(Ordering::Acquire) {
        if control.buffer_failed.load(Ordering::Acquire) {
            return Err("audio output supplied an incomplete frame".into());
        }
        let requested = control.playing();
        if requested != playing {
            if requested {
                stream.play().map_err(|e| e.to_string())?;
            } else {
                stream.pause().map_err(|e| e.to_string())?;
            }
            playing = requested;
        }
        if control
            .error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
        {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_eof_cannot_cancel_a_newer_play_request() {
        let state = Control::new(0);
        state.update(Some(true));
        let old = state.command.load(Ordering::Acquire);
        state.update(Some(true));
        state.finish(old);
        assert!(state.playing());
        state.finish(state.command.load(Ordering::Acquire));
        assert!(!state.playing());
    }

    #[test]
    fn released_owner_has_separate_control_from_future_output() {
        let mut player = Playback::new(Arc::new(Recording {
            samples: vec![0.; 100],
            sample_rate: 100,
            channels: 1,
        }))
        .unwrap();
        let old = Arc::clone(&player.control);
        player.seek_seconds(0.5);
        player.release_output();
        assert!(old.closed.load(Ordering::Acquire));
        assert!(!player.control.closed.load(Ordering::Acquire));
        old.fail("late error".into());
        assert!(player.status().error.is_none());
        assert_eq!(player.status().position_seconds, 0.5);
    }
}
