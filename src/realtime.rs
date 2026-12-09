//! one owner thread keeps both native streams and input, only owned snapshots reach the UI
use crate::{
    audio::Capture,
    core::{Analyzer, AnalyzerOptions, LiveOutput, LivePitch, NativeLive, Pcm, SpectrumFrame},
    recording::Recording,
    session::Input,
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, Ordering},
    },
    thread,
    time::Duration,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Starting,
    Recording,
    Pausing,
    Paused,
    Finished,
    Error,
}
#[derive(Clone)]
pub struct Snapshot {
    pub phase: Phase,
    pub elapsed: f64,
    pub pitch: Vec<LivePitch>,
    pub spectra: Vec<Arc<SpectrumFrame>>,
    pub audio: Option<Arc<Recording>>,
    pub error: Option<String>,
}
impl Default for Snapshot {
    fn default() -> Self {
        Self {
            phase: Phase::Starting,
            elapsed: 0.,
            pitch: Vec::new(),
            spectra: Vec::new(),
            audio: None,
            error: None,
        }
    }
}
struct Shared {
    data: Mutex<Snapshot>,
    command: AtomicU8,
}
pub struct LiveSession {
    shared: Arc<Shared>,
}

impl LiveSession {
    pub fn start(models: PathBuf, options: AnalyzerOptions, rate: f64) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            data: Mutex::new(Snapshot::default()),
            command: AtomicU8::new(0),
        });
        let worker = Arc::clone(&shared);
        thread::Builder::new()
            .name("pitchee-realtime".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let mut analyzer =
                        Analyzer::new_with_options(&models, options).map_err(|e| e.to_string())?;
                    if worker.command.load(Ordering::Acquire) == 2 {
                        return Ok(());
                    }
                    let mut native = analyzer.realtime(rate).map_err(|e| e.to_string())?;
                    run(&worker, &mut native, || {
                        Capture::start_realtime().map_err(|e| e.to_string())
                    })
                }))
                .unwrap_or_else(|_| Err("realtime worker stopped unexpectedly".into()));
                let mut data = worker.data.lock().unwrap_or_else(|e| e.into_inner());
                match result {
                    Ok(()) => data.phase = Phase::Finished,
                    Err(error) => {
                        data.phase = Phase::Error;
                        data.error = Some(error);
                    }
                }
            })?;
        Ok(Self { shared })
    }
    pub fn snapshot(&self) -> Snapshot {
        self.shared
            .data
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    pub fn pause(&self) {
        let _ = self
            .shared
            .command
            .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire);
    }
    pub fn resume(&self) {
        let mut data = self.shared.data.lock().unwrap_or_else(|e| e.into_inner());
        if self
            .shared
            .command
            .compare_exchange(1, 0, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            data.phase = Phase::Starting;
        }
    }
    pub fn stop(&self) {
        self.shared.command.store(2, Ordering::Release);
    }
}
impl Drop for LiveSession {
    fn drop(&mut self) {
        self.stop();
    }
}

trait Engine {
    fn process(&mut self, samples: &[f32]) -> Result<LiveOutput, String>;
}
impl Engine for NativeLive<'_> {
    fn process(&mut self, samples: &[f32]) -> Result<LiveOutput, String> {
        NativeLive::process(
            self,
            Pcm::new(samples, 16000, 1).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())
    }
}

struct Mono16k {
    rate: u32,
    channels: usize,
    frames: u64,
    next: u64,
    previous: f32,
}
impl Mono16k {
    fn new(rate: u32, channels: u16) -> Result<Self, String> {
        if rate == 0 || channels == 0 {
            return Err("invalid realtime input format".into());
        }
        Ok(Self {
            rate,
            channels: usize::from(channels),
            frames: 0,
            next: 0,
            previous: 0.,
        })
    }
    fn push(&mut self, samples: &[f32]) -> Vec<f32> {
        let mut output = Vec::new();
        for frame in samples.chunks_exact(self.channels) {
            let current = frame.iter().map(|sample| f64::from(*sample)).sum::<f64>() as f32
                / self.channels as f32;
            while self.next * u64::from(self.rate) <= self.frames * 16000 {
                let fraction = (self.next as f64 * f64::from(self.rate) / 16000.
                    - self.frames.saturating_sub(1) as f64)
                    .clamp(0., 1.) as f32;
                output.push(if self.frames == 0 {
                    current
                } else {
                    self.previous + (current - self.previous) * fraction
                });
                self.next += 1;
            }
            self.previous = current;
            self.frames += 1;
        }
        output
    }
    fn finish(&mut self) -> Vec<f32> {
        let mut output = Vec::new();
        while self.next * u64::from(self.rate) < self.frames * 16000 {
            output.push(self.previous);
            self.next += 1;
        }
        output
    }
}

fn publish(shared: &Shared, engine: &mut impl Engine, samples: &[f32]) -> Result<(), String> {
    if samples.is_empty() {
        return Ok(());
    }
    let output = engine.process(samples)?;
    let mut data = shared.data.lock().unwrap_or_else(|e| e.into_inner());
    if data.pitch.len() + output.pitch.len() > 65536 {
        return Err("realtime point limit exceeded".into());
    }
    if let (Some(last), Some(first)) = (data.pitch.last(), output.pitch.first())
        && first.seconds < last.seconds
    {
        return Err("realtime pitch clock moved backwards".into());
    }
    data.pitch.extend(output.pitch);
    if let Some(frame) = output.spectrum {
        if data.spectra.len() >= 2048 {
            return Err("spectrum snapshot limit exceeded".into());
        }
        data.spectra.push(Arc::new(frame));
    }
    Ok(())
}

fn ingest(
    shared: &Shared,
    engine: &mut impl Engine,
    converter: &mut Option<Mono16k>,
    consumed: &mut usize,
    offset: usize,
    recording: &Recording,
) -> Result<(), String> {
    recording.validate().map_err(|e| e.to_string())?;
    let converter = match converter {
        Some(converter) => converter,
        slot @ None => slot.insert(Mono16k::new(recording.sample_rate, recording.channels)?),
    };
    if converter.rate != recording.sample_rate
        || converter.channels != usize::from(recording.channels)
    {
        return Err(
            "input format changed while the session was paused; start a new session".into(),
        );
    }
    let end = offset + recording.samples.len() / converter.channels;
    // a large callback can skip a suffix hop, defer the gap to the full final drain
    if offset > *consumed {
        return Ok(());
    }
    let start = (*consumed).max(offset);
    let global_remaining =
        (u64::from(converter.rate) * 120).saturating_sub(converter.frames) as usize;
    let count = end.saturating_sub(start).min(global_remaining);
    if count > 0 {
        let start_sample = (start - offset) * converter.channels;
        let samples = converter
            .push(&recording.samples[start_sample..start_sample + count * converter.channels]);
        *consumed = start + count;
        publish(shared, engine, &samples)?;
    }
    Ok(())
}

fn run<C: Input>(
    shared: &Shared,
    engine: &mut impl Engine,
    mut input: impl FnMut() -> Result<C, String>,
) -> Result<(), String> {
    let mut converter = None;
    let mut retained: Option<Recording> = None;
    loop {
        if shared.command.load(Ordering::Acquire) == 2 {
            break;
        }
        if shared.command.load(Ordering::Acquire) == 1 {
            shared.data.lock().unwrap_or_else(|e| e.into_inner()).phase = Phase::Paused;
            thread::sleep(Duration::from_millis(20));
            continue;
        }
        let mut capture = input()?;
        shared.data.lock().unwrap_or_else(|e| e.into_inner()).phase = Phase::Recording;
        let previous_seconds = retained.as_ref().map_or(0., |audio| {
            audio.samples.len() as f64 / f64::from(audio.sample_rate) / f64::from(audio.channels)
        });
        let mut consumed = 0;
        let mut fault = None;
        loop {
            if shared.command.load(Ordering::Acquire) != 0 {
                break;
            }
            match capture.status() {
                Ok(status) => {
                    shared
                        .data
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .elapsed = (previous_seconds + status.duration.as_secs_f64()).min(120.);
                    if status.reached_limit
                        || previous_seconds + status.duration.as_secs_f64() >= 120.
                    {
                        shared.command.store(2, Ordering::Release);
                        break;
                    }
                }
                Err(crate::audio::AudioError::Empty) => {}
                Err(error) => {
                    fault = Some(error.to_string());
                    break;
                }
            }
            if let Some(window) = capture.window() {
                if let Err(error) = ingest(
                    shared,
                    engine,
                    &mut converter,
                    &mut consumed,
                    window.start_frame as usize,
                    &window.recording,
                ) {
                    fault = Some(error);
                    break;
                }
            } else {
                thread::sleep(Duration::from_millis(10));
            }
        }
        shared.data.lock().unwrap_or_else(|e| e.into_inner()).phase = Phase::Pausing;
        let (mut audio, _pending) = capture.finish().map_err(|e| e.to_string())?;
        audio.validate().map_err(|e| e.to_string())?;
        let previous = retained.get_or_insert_with(|| Recording {
            samples: Vec::new(),
            sample_rate: audio.sample_rate,
            channels: audio.channels,
        });
        if previous.sample_rate != audio.sample_rate || previous.channels != audio.channels {
            return Err("input format changed; start a new session".into());
        }
        let remaining = (u64::from(audio.sample_rate) * u64::from(audio.channels) * 120) as usize
            - previous.samples.len();
        audio.samples.truncate(remaining);
        previous.samples.extend_from_slice(&audio.samples);
        {
            let mut data = shared.data.lock().unwrap_or_else(|e| e.into_inner());
            data.elapsed = previous.samples.len() as f64
                / f64::from(previous.sample_rate)
                / f64::from(previous.channels);
            data.audio = Some(Arc::new(Recording {
                samples: previous.samples.clone(),
                sample_rate: previous.sample_rate,
                channels: previous.channels,
            }));
        }
        if let Some(error) = fault {
            return Err(error);
        }
        ingest(shared, engine, &mut converter, &mut consumed, 0, &audio)?;
        if shared.command.load(Ordering::Acquire) == 2 {
            break;
        }
        shared.data.lock().unwrap_or_else(|e| e.into_inner()).phase = Phase::Paused;
    }
    if let Some(mut converter) = converter {
        publish(shared, engine, &converter.finish())?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn paused_fixture() -> LiveSession {
        LiveSession {
            shared: Arc::new(Shared {
                data: Mutex::new(Snapshot {
                    phase: Phase::Paused,
                    ..Snapshot::default()
                }),
                command: AtomicU8::new(1),
            }),
        }
    }

    struct FakeInput {
        audio: Recording,
        window: Option<crate::audio::CaptureWindow>,
        limit: bool,
    }
    impl Input for FakeInput {
        fn status(&self) -> Result<crate::audio::CaptureStatus, crate::audio::AudioError> {
            Ok(crate::audio::CaptureStatus {
                duration: Duration::from_secs(6),
                reached_limit: self.limit,
            })
        }
        fn window(&mut self) -> Option<crate::audio::CaptureWindow> {
            self.window.take()
        }
        fn finish(
            self,
        ) -> Result<(Recording, Vec<crate::audio::CaptureWindow>), crate::audio::AudioError>
        {
            Ok((self.audio, Vec::new()))
        }
    }
    struct FakeEngine {
        shared: Arc<Shared>,
        count: std::rc::Rc<std::cell::Cell<usize>>,
        pause_first: bool,
    }
    impl Engine for FakeEngine {
        fn process(&mut self, samples: &[f32]) -> Result<LiveOutput, String> {
            let count = self.count.get() + samples.len();
            self.count.set(count);
            if self.pause_first {
                self.pause_first = false;
                self.shared.command.store(1, Ordering::Release);
            }
            Ok(LiveOutput {
                pitch: vec![LivePitch {
                    seconds: count as f64 / 16000.,
                    hz: Some(220.),
                    confidence: 1.,
                }],
                spectrum: None,
            })
        }
    }

    #[test]
    fn pause_resume_drains_raw_tail_once_and_retains_audio_without_speech_gate() {
        let shared = Arc::new(Shared {
            data: Mutex::new(Snapshot::default()),
            command: AtomicU8::new(0),
        });
        let worker = Arc::clone(&shared);
        let thread = thread::spawn(move || {
            let count = std::rc::Rc::new(std::cell::Cell::new(0));
            let mut engine = FakeEngine {
                shared: Arc::clone(&worker),
                count: count.clone(),
                pause_first: true,
            };
            let mut take = 0;
            run(&worker, &mut engine, || {
                take += 1;
                let audio = Recording {
                    samples: vec![0.; 600],
                    sample_rate: 100,
                    channels: 1,
                };
                let window = if take == 1 {
                    Some(crate::audio::CaptureWindow {
                        start_frame: 0,
                        recording: Recording {
                            samples: audio.samples.clone(),
                            sample_rate: 100,
                            channels: 1,
                        },
                    })
                } else {
                    None
                };
                Ok(FakeInput {
                    audio,
                    window,
                    limit: take == 2,
                })
            })
            .unwrap();
            (count.get(), take)
        });
        let session = LiveSession {
            shared: Arc::clone(&shared),
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while session.snapshot().phase != Phase::Paused {
            assert!(std::time::Instant::now() < deadline);
            thread::yield_now();
        }
        assert_eq!(session.snapshot().audio.unwrap().samples.len(), 600);
        session.resume();
        let (samples, takes) = thread.join().unwrap();
        assert_eq!(samples, 192000);
        assert_eq!(takes, 2);
        let data = session.snapshot();
        assert_eq!(data.audio.unwrap().samples.len(), 1200);
        assert_eq!(data.elapsed, 12.);
        assert!(data.pitch.iter().all(|point| point.hz == Some(220.)));
    }

    #[test]
    fn streaming_resampling_is_chunk_invariant_and_keeps_interpolation_clock() {
        let samples = [0., 0., 0.5, 0.5, 1., 1., -0.5, -0.5];
        let mut whole = Mono16k::new(8000, 2).unwrap();
        let mut expected = whole.push(&samples);
        expected.extend(whole.finish());
        let mut split = Mono16k::new(8000, 2).unwrap();
        let mut actual = Vec::new();
        for frame in samples.as_chunks::<2>().0 {
            actual.extend(split.push(frame));
        }
        actual.extend(split.finish());
        assert_eq!(expected, actual);
        assert_eq!(actual, [0., 0.25, 0.5, 0.75, 1., 0.25, -0.5, -0.5]);
    }
}
