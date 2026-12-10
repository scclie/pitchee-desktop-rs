//! source PianoSoundEngine envelopes with a bounded desktop polyphonic mix
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

#[derive(Clone, Copy, Debug)]
pub struct Note {
    pub midi: u8,
    pub name: &'static str,
}
impl Note {
    pub fn frequency(self) -> f64 {
        440. * 2_f64.powf((f64::from(self.midi) - 69.) / 12.)
    }
}
pub const NOTES: [Note; 24] = [
    Note {
        midi: 42,
        name: "F#2",
    },
    Note {
        midi: 43,
        name: "G2",
    },
    Note {
        midi: 44,
        name: "G#2",
    },
    Note {
        midi: 45,
        name: "A2",
    },
    Note {
        midi: 46,
        name: "A#2",
    },
    Note {
        midi: 47,
        name: "B2",
    },
    Note {
        midi: 48,
        name: "C3",
    },
    Note {
        midi: 49,
        name: "C#3",
    },
    Note {
        midi: 50,
        name: "D3",
    },
    Note {
        midi: 51,
        name: "D#3",
    },
    Note {
        midi: 52,
        name: "E3",
    },
    Note {
        midi: 53,
        name: "F3",
    },
    Note {
        midi: 54,
        name: "F#3",
    },
    Note {
        midi: 55,
        name: "G3",
    },
    Note {
        midi: 56,
        name: "G#3",
    },
    Note {
        midi: 57,
        name: "A3",
    },
    Note {
        midi: 58,
        name: "A#3",
    },
    Note {
        midi: 59,
        name: "B3",
    },
    Note {
        midi: 60,
        name: "C4",
    },
    Note {
        midi: 61,
        name: "C#4",
    },
    Note {
        midi: 62,
        name: "D4",
    },
    Note {
        midi: 63,
        name: "D#4",
    },
    Note {
        midi: 64,
        name: "E4",
    },
    Note {
        midi: 65,
        name: "F4",
    },
];

#[derive(Clone, Copy)]
struct Voice {
    phase: f64,
    age: f64,
    release: f64,
    held: bool,
    active: bool,
}
impl Default for Voice {
    fn default() -> Self {
        Self {
            phase: 0.,
            age: 0.,
            release: 1.,
            held: false,
            active: false,
        }
    }
}
pub struct Synth {
    voices: [Voice; 24],
    frequencies: [f64; 24],
}
impl Default for Synth {
    fn default() -> Self {
        Self {
            voices: [Voice::default(); 24],
            frequencies: NOTES.map(Note::frequency),
        }
    }
}
impl Synth {
    pub fn note_on(&mut self, index: usize) -> bool {
        let Some(voice) = self.voices.get_mut(index) else {
            return false;
        };
        if !voice.active {
            voice.phase = 0.;
        }
        voice.age = 0.;
        voice.release = 1.;
        voice.held = true;
        voice.active = true;
        true
    }
    pub fn note_off(&mut self, index: usize) {
        if let Some(voice) = self.voices.get_mut(index) {
            voice.held = false;
        }
    }
    pub fn all_off(&mut self) {
        for voice in &mut self.voices {
            voice.held = false;
        }
    }
    pub fn active(&self) -> bool {
        self.voices.iter().any(|voice| voice.active)
    }
    pub fn render(
        &mut self,
        output: &mut [f32],
        rate: u32,
        channels: u16,
    ) -> Result<(), &'static str> {
        self.render_into(output, rate, channels)
    }
    fn render_into<T: cpal::Sample + cpal::FromSample<f32>>(
        &mut self,
        output: &mut [T],
        rate: u32,
        channels: u16,
    ) -> Result<(), &'static str> {
        if !(8000..=384000).contains(&rate)
            || channels == 0
            || channels > 64
            || !output.len().is_multiple_of(usize::from(channels))
        {
            return Err("invalid piano output configuration");
        }
        let step = 1. / f64::from(rate);
        for frame in output.chunks_exact_mut(usize::from(channels)) {
            let mut mixed = 0.;
            for (voice, frequency) in self.voices.iter_mut().zip(self.frequencies) {
                if !voice.active {
                    continue;
                }
                voice.age += step;
                if !voice.held {
                    voice.release = (voice.release - step / 0.008).max(0.);
                }
                if voice.release == 0. {
                    voice.active = false;
                    continue;
                }
                let attack = (voice.age / 0.006).min(1.);
                let decay = 0.65 + 0.35 * (-0.9 * voice.age).exp();
                let raw = attack * decay * voice.release * voice.phase.sin();
                mixed += (raw * 1.8).tanh() / 1.8_f64.tanh();
                voice.phase += std::f64::consts::TAU * frequency * step;
                if voice.phase >= std::f64::consts::TAU {
                    voice.phase -= std::f64::consts::TAU;
                }
            }
            // reserve headroom for chords instead of summing full-scale phone voices
            frame.fill(T::from_sample(((mixed * 0.25).tanh() * 0.65) as f32));
        }
        Ok(())
    }
}

pub trait ToneOutput {
    fn note_on(&mut self, index: usize) -> Result<(), String>;
    fn note_off(&mut self, index: usize);
    fn all_off(&mut self);
    fn error(&self) -> Option<String>;
}

struct Control {
    notes: [AtomicU64; 24],
    activity: AtomicU64,
    rendered: AtomicU64,
    audible: AtomicBool,
    closed: AtomicBool,
    failed: AtomicBool,
    error: Mutex<Option<String>>,
}
impl Default for Control {
    fn default() -> Self {
        Self {
            notes: std::array::from_fn(|_| AtomicU64::new(0)),
            activity: AtomicU64::new(0),
            rendered: AtomicU64::new(0),
            audible: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            error: Mutex::new(None),
        }
    }
}
impl Control {
    fn release(&self) {
        for note in &self.notes {
            note.fetch_and(!1, Ordering::AcqRel);
        }
        self.closed.store(true, Ordering::Release);
    }
}

#[derive(Default)]
pub struct PianoEngine {
    control: Arc<Control>,
    owner: Option<thread::JoinHandle<()>>,
    previous: Option<Arc<Control>>,
}
impl ToneOutput for PianoEngine {
    fn note_on(&mut self, index: usize) -> Result<(), String> {
        if index >= NOTES.len() {
            return Err("invalid piano note".into());
        }
        if self.control.closed.load(Ordering::Acquire)
            || self.owner.as_ref().is_some_and(|owner| owner.is_finished())
        {
            self.all_off();
        }
        self.previous = None;
        // only the UI owner writes note gates, the callback only observes them
        let note = &self.control.notes[index];
        note.store(
            (note.load(Ordering::Acquire).wrapping_add(2) & !1) | 1,
            Ordering::Release,
        );
        self.control.activity.fetch_add(1, Ordering::AcqRel);
        if self.owner.is_none() {
            let control = Arc::clone(&self.control);
            self.owner = Some(
                thread::Builder::new()
                    .name("pitchee-piano".into())
                    .spawn(move || {
                        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            run(&control)
                        }))
                        .unwrap_or_else(|_| Err("piano output worker stopped unexpectedly".into()));
                        if let Err(error) = result {
                            *control.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(error);
                        }
                        control.closed.store(true, Ordering::Release);
                    })
                    .map_err(|error| {
                        self.control.closed.store(true, Ordering::Release);
                        error.to_string()
                    })?,
            );
        }
        Ok(())
    }
    fn note_off(&mut self, index: usize) {
        if let Some(note) = self.control.notes.get(index) {
            note.fetch_and(!1, Ordering::AcqRel);
        }
    }
    fn all_off(&mut self) {
        self.control.release();
        self.previous = Some(Arc::clone(&self.control));
        self.control = Arc::new(Control::default());
        self.owner.take();
    }
    fn error(&self) -> Option<String> {
        self.control
            .error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .or_else(|| {
                self.previous.as_ref().and_then(|state| {
                    state
                        .error
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .clone()
                })
            })
    }
}
impl Drop for PianoEngine {
    fn drop(&mut self) {
        self.control.release();
    }
}

fn stream<T: cpal::SizedSample + cpal::FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    state: &Arc<Control>,
) -> Result<cpal::Stream, String> {
    let control = Arc::clone(state);
    let errors = Arc::clone(state);
    let rate = config.sample_rate.0;
    let channels = config.channels;
    let mut synth = Synth::default();
    let mut seen = [0; 24];
    device
        .build_output_stream(
            config,
            move |output: &mut [T], _| {
                let activity = control.activity.load(Ordering::Acquire);
                if control.closed.load(Ordering::Acquire) {
                    synth.all_off();
                } else {
                    for (index, seen) in seen.iter_mut().enumerate() {
                        let command = control.notes[index].load(Ordering::Acquire);
                        if command & !1 != *seen {
                            synth.note_on(index);
                            *seen = command & !1;
                        }
                        if command & 1 == 0 {
                            synth.note_off(index);
                        }
                    }
                }
                if synth.render_into(output, rate, channels).is_err() {
                    output.fill(T::from_sample(0.));
                    control.failed.store(true, Ordering::Release);
                }
                control.audible.store(synth.active(), Ordering::Release);
                control.rendered.store(activity, Ordering::Release);
            },
            move |_| errors.failed.store(true, Ordering::Release),
            None,
        )
        .map_err(|error| error.to_string())
}

fn run(control: &Arc<Control>) -> Result<(), String> {
    if control.closed.load(Ordering::Acquire) {
        return Ok(());
    }
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no default audio output is available")?;
    let supported = device
        .default_output_config()
        .map_err(|error| error.to_string())?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    if !(8000..=384000).contains(&config.sample_rate.0)
        || config.channels == 0
        || config.channels > 64
    {
        return Err("invalid piano output configuration".into());
    }
    // create, control and drop the stream on this owner, never on GPUI's thread
    let stream = match format {
        cpal::SampleFormat::F32 => stream::<f32>(&device, &config, control),
        cpal::SampleFormat::I16 => stream::<i16>(&device, &config, control),
        cpal::SampleFormat::U16 => stream::<u16>(&device, &config, control),
        _ => return Err("piano output sample format is unsupported".into()),
    }?;
    let mut playing = false;
    while !control.closed.load(Ordering::Acquire) {
        if control.failed.load(Ordering::Acquire) {
            return Err("piano audio output failed".into());
        }
        let requested = control
            .notes
            .iter()
            .any(|note| note.load(Ordering::Acquire) & 1 != 0)
            || control.audible.load(Ordering::Acquire)
            || control.activity.load(Ordering::Acquire) != control.rendered.load(Ordering::Acquire);
        if requested != playing {
            if requested {
                stream.play().map_err(|error| error.to_string())?
            } else {
                stream.pause().map_err(|error| error.to_string())?
            }
            playing = requested;
        }
        thread::sleep(Duration::from_millis(5));
    }
    if playing {
        thread::sleep(Duration::from_millis(60));
    }
    Ok(())
}
