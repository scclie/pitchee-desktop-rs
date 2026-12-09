use crate::{recording::Recording, speech::VadWindowPlanner};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{
    error::Error,
    fmt,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    time::{Duration, Instant},
};

#[derive(Debug)]
pub enum AudioError {
    InputBusy,
    NoInput,
    Device(String),
    UnsupportedFormat,
    InvalidConfig,
    Allocation,
    InvalidSamples,
    IncompleteFrame,
    Empty,
    StreamFailed,
    CallbackBusy,
    Stalled,
    Closed,
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InputBusy => "another recording is still stopping; try again shortly",
            Self::NoInput => "no default audio input is available",
            Self::Device(reason) => return write!(f, "could not open audio input: {reason}"),
            Self::UnsupportedFormat => "audio input sample format is unsupported",
            Self::InvalidConfig => "audio input configuration exceeds recording limits",
            Self::Allocation => "could not allocate the bounded capture buffer",
            Self::InvalidSamples => "audio input samples must be finite and between -1 and 1",
            Self::IncompleteFrame => "audio input ended with an incomplete frame",
            Self::Empty => "audio input has not supplied any complete frames",
            Self::StreamFailed => "audio input stream failed",
            Self::CallbackBusy => {
                "audio input callbacks overlapped or capture state was unavailable"
            }
            Self::Stalled => "audio input has not supplied samples for five seconds",
            Self::Closed => "audio capture has already been finalized",
        };
        f.write_str(message)
    }
}

impl Error for AudioError {}

pub struct Capture {
    stream: Option<cpal::Stream>,
    shared: Arc<Shared>,
    windows: Option<Receiver<CaptureWindow>>,
    _lease: InputLease,
}

static INPUT_OPEN: AtomicBool = AtomicBool::new(false);
struct InputLease;
impl InputLease {
    fn acquire() -> Result<Self, AudioError> {
        INPUT_OPEN
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| Self)
            .map_err(|_| AudioError::InputBusy)
    }
}
impl Drop for InputLease {
    fn drop(&mut self) {
        INPUT_OPEN.store(false, Ordering::Release);
    }
}

pub struct CaptureWindow {
    pub start_frame: u64,
    pub recording: Recording,
}

/// observation only, no stream ownership or access to the callback buffer
#[derive(Clone, Default)]
pub struct CaptureMeter(Arc<AtomicU32>);

impl CaptureMeter {
    pub fn take_peak(&self) -> f32 {
        f32::from_bits(self.0.swap(0, Ordering::AcqRel))
    }
}

impl Capture {
    pub fn start() -> Result<Self, AudioError> {
        Self::open(None)
    }

    pub fn start_assessment() -> Result<Self, AudioError> {
        Self::open(Some(60))
    }

    pub fn start_realtime() -> Result<Self, AudioError> {
        Self::open(Some(120))
    }

    fn open(seconds: Option<usize>) -> Result<Self, AudioError> {
        // the lease drops after the stream, including during cross-screen cancellation
        let lease = InputLease::acquire()?;
        let device = cpal::default_host()
            .default_input_device()
            .ok_or(AudioError::NoInput)?;
        let supported = device
            .default_input_config()
            .map_err(|e| AudioError::Device(e.to_string()))?;
        let format = supported.sample_format();
        if !matches!(
            format,
            cpal::SampleFormat::F32 | cpal::SampleFormat::I16 | cpal::SampleFormat::U16
        ) {
            return Err(AudioError::UnsupportedFormat);
        }
        let config: cpal::StreamConfig = supported.into();
        let (shared, windows) = if let Some(seconds) = seconds {
            let (shared, windows) =
                Shared::streaming(config.sample_rate.0, config.channels, seconds)?;
            (shared, Some(windows))
        } else {
            (Shared::new(config.sample_rate.0, config.channels)?, None)
        };
        let shared = Arc::new(shared);
        let stream = match format {
            cpal::SampleFormat::F32 => input_stream::<f32>(&device, &config, &shared),
            cpal::SampleFormat::I16 => input_stream::<i16>(&device, &config, &shared),
            cpal::SampleFormat::U16 => input_stream::<u16>(&device, &config, &shared),
            _ => return Err(AudioError::UnsupportedFormat),
        }
        .map_err(|e| AudioError::Device(e.to_string()))?;
        stream
            .play()
            .map_err(|e| AudioError::Device(e.to_string()))?;
        shared.activate_at(shared.elapsed_ms());
        Ok(Self {
            stream: Some(stream),
            shared,
            windows,
            _lease: lease,
        })
    }

    /// empty until the first complete frame, then captured duration and limit state
    /// stream, sample and five-second inactivity failures are sticky until stop
    pub fn status(&self) -> Result<CaptureStatus, AudioError> {
        self.shared.status()
    }

    pub fn meter(&self) -> CaptureMeter {
        self.shared.meter.clone()
    }

    pub fn stop(mut self) -> Result<Recording, AudioError> {
        drop(self.stream.take());
        self.shared.finish()
    }

    pub fn try_window(&self) -> Option<CaptureWindow> {
        self.windows.as_ref()?.try_recv().ok()
    }

    /// dropping the stream fences publication before the caller drains the final windows
    pub fn stop_assessment(mut self) -> Result<(Recording, Vec<CaptureWindow>), AudioError> {
        drop(self.stream.take());
        let recording = self.shared.finish()?;
        let windows = self
            .windows
            .take()
            .map_or_else(Vec::new, |rx| rx.try_iter().collect());
        Ok((recording, windows))
    }
}

fn input_stream<T: cpal::SizedSample + Normalize>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    shared: &Arc<Shared>,
) -> Result<cpal::Stream, cpal::BuildStreamError> {
    let data = Arc::clone(shared);
    let errors = Arc::clone(shared);
    device.build_input_stream(
        config,
        move |samples: &[T], _| data.push(samples),
        move |_| errors.fail(Failure::Stream),
        None,
    )
}

#[derive(Debug, Clone, Copy)]
pub struct CaptureStatus {
    pub duration: Duration,
    pub reached_limit: bool,
}

#[repr(u8)]
enum Failure {
    Stream = 1,
    InvalidSamples,
    CallbackBusy,
    Stalled,
}

struct Buffer {
    samples: Vec<f32>,
    closed: bool,
    publication: Option<Publication>,
}

struct Publication {
    planner: VadWindowPlanner,
    spare: Vec<Vec<f32>>,
    outgoing: SyncSender<CaptureWindow>,
}

struct Shared {
    meter: CaptureMeter,
    buffer: Mutex<Buffer>,
    rate: u32,
    channels: u16,
    limit: usize,
    captured: AtomicUsize,
    failure: AtomicU8,
    started: Instant,
    activated_ms: AtomicU64,
    last_samples_ms: AtomicU64,
}

impl Shared {
    fn new(rate: u32, channels: u16) -> Result<Self, AudioError> {
        Self::with_limit(rate, channels, 120)
    }

    fn with_limit(rate: u32, channels: u16, seconds: usize) -> Result<Self, AudioError> {
        let align = channels
            .checked_mul(4)
            .filter(|&n| n != 0)
            .ok_or(AudioError::InvalidConfig)?;
        if rate == 0 || rate.checked_mul(u32::from(align)).is_none() {
            return Err(AudioError::InvalidConfig);
        }
        let limit = sample_limit(rate as usize, usize::from(channels), seconds)?;
        let mut samples = Vec::new();
        samples
            .try_reserve_exact(limit)
            .map_err(|_| AudioError::Allocation)?;
        Ok(Self {
            meter: CaptureMeter::default(),
            buffer: Mutex::new(Buffer {
                samples,
                closed: false,
                publication: None,
            }),
            rate,
            channels,
            limit,
            captured: AtomicUsize::new(0),
            failure: AtomicU8::new(0),
            started: Instant::now(),
            activated_ms: AtomicU64::new(u64::MAX),
            last_samples_ms: AtomicU64::new(0),
        })
    }

    #[cfg(test)]
    fn assessment(rate: u32, channels: u16) -> Result<(Self, Receiver<CaptureWindow>), AudioError> {
        Self::streaming(rate, channels, 60)
    }

    fn streaming(
        rate: u32,
        channels: u16,
        seconds: usize,
    ) -> Result<(Self, Receiver<CaptureWindow>), AudioError> {
        let mut state = Self::with_limit(rate, channels, seconds)?;
        let planner =
            VadWindowPlanner::new(u64::from(rate)).map_err(|_| AudioError::InvalidConfig)?;
        let step = (u64::from(rate) * 300 / 1000) as usize;
        let count = (state.limit / usize::from(channels)) / step + 1;
        let capacity = (u64::from(rate) * 900 / 1000) as usize * usize::from(channels);
        let (outgoing, windows) = mpsc::sync_channel(count);
        // each possible hop owns a preallocated suffix, the callback never allocates or waits
        // retaining all windows avoids losing speech when inference is slower than capture
        let mut spare = Vec::new();
        spare
            .try_reserve_exact(count)
            .map_err(|_| AudioError::Allocation)?;
        for _ in 0..count {
            let mut samples = Vec::new();
            samples
                .try_reserve_exact(capacity)
                .map_err(|_| AudioError::Allocation)?;
            spare.push(samples);
        }
        state
            .buffer
            .get_mut()
            .map_err(|_| AudioError::CallbackBusy)?
            .publication = Some(Publication {
            planner,
            spare,
            outgoing,
        });
        Ok((state, windows))
    }

    fn push<T: Normalize>(&self, samples: &[T]) {
        if self.failure.load(Ordering::Acquire) != 0
            || self.captured.load(Ordering::Acquire) == self.limit
        {
            return;
        }
        // only callbacks touch this lock during capture, polling uses atomics
        // unexpected callback overlap is a sticky capture failure
        let Ok(mut buffer) = self.buffer.try_lock() else {
            self.fail(Failure::CallbackBusy);
            return;
        };
        if buffer.closed {
            return;
        }
        let previous_frames = buffer.samples.len() / usize::from(self.channels);
        let remaining = self.limit - buffer.samples.len();
        let mut peak = 0_f32;
        for sample in samples.iter().take(remaining) {
            let value = sample.normalize();
            if !value.is_finite() || !(-1.0..=1.0).contains(&value) {
                self.fail(Failure::InvalidSamples);
                return;
            }
            buffer.samples.push(value);
            peak = peak.max(value.abs());
        }
        // positive float bits preserve ordering, only one atomic update per callback
        self.meter.0.fetch_max(peak.to_bits(), Ordering::Release);
        if !samples.is_empty() {
            self.last_samples_ms
                .store(self.elapsed_ms(), Ordering::Release);
        }
        self.captured.store(buffer.samples.len(), Ordering::Release);
        let Buffer {
            samples,
            publication,
            ..
        } = &mut *buffer;
        if let Some(publication) = publication {
            let frames = samples.len() / usize::from(self.channels);
            if let Ok(Some(bounds)) = publication
                .planner
                .ingest_frames((frames - previous_frames) as u64)
            {
                let Some(mut window) = publication.spare.pop() else {
                    self.fail(Failure::CallbackBusy);
                    return;
                };
                let start = bounds.start_frame as usize * usize::from(self.channels);
                let end = bounds.end_frame as usize * usize::from(self.channels);
                window.extend_from_slice(&samples[start..end]);
                if publication
                    .outgoing
                    .try_send(CaptureWindow {
                        start_frame: bounds.start_frame,
                        recording: Recording {
                            samples: window,
                            sample_rate: self.rate,
                            channels: self.channels,
                        },
                    })
                    .is_err()
                {
                    self.fail(Failure::CallbackBusy);
                }
            }
        }
    }

    fn finish(&self) -> Result<Recording, AudioError> {
        // the stream is dropped first, this lock also fences any in-flight callback
        // closed prevents late callback handles from changing the returned recording
        let mut buffer = self.buffer.lock().map_err(|_| AudioError::CallbackBusy)?;
        if buffer.closed {
            return Err(AudioError::Closed);
        }
        buffer.closed = true;
        match self.status() {
            Err(AudioError::Empty) => {}
            result => {
                result?;
            }
        }
        if !buffer
            .samples
            .len()
            .is_multiple_of(usize::from(self.channels))
        {
            return Err(AudioError::IncompleteFrame);
        }
        if buffer.samples.is_empty() {
            return Err(AudioError::Empty);
        }
        Ok(Recording {
            samples: std::mem::take(&mut buffer.samples),
            sample_rate: self.rate,
            channels: self.channels,
        })
    }

    fn elapsed_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn activate_at(&self, millis: u64) {
        // startup grace applies only before samples arrive, callbacks during play
        // keep their own activity timestamp and any failure remains sticky
        let _ = self.activated_ms.compare_exchange(
            u64::MAX,
            millis,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }

    fn status(&self) -> Result<CaptureStatus, AudioError> {
        self.status_at(self.elapsed_ms())
    }

    fn status_at(&self, millis: u64) -> Result<CaptureStatus, AudioError> {
        let captured = self.captured.load(Ordering::Acquire);
        let reached_limit = captured == self.limit;
        let last_activity = if captured == 0 {
            self.activated_ms.load(Ordering::Acquire)
        } else {
            self.last_samples_ms.load(Ordering::Acquire)
        };
        if !reached_limit && millis.saturating_sub(last_activity) >= 5_000 {
            self.fail(Failure::Stalled);
        }
        match self.failure.load(Ordering::Acquire) {
            0 => {}
            1 => return Err(AudioError::StreamFailed),
            2 => return Err(AudioError::InvalidSamples),
            3 => return Err(AudioError::CallbackBusy),
            _ => return Err(AudioError::Stalled),
        }
        let frames = captured / usize::from(self.channels);
        if frames == 0 {
            return Err(AudioError::Empty);
        }
        Ok(CaptureStatus {
            duration: Duration::from_secs_f64(frames as f64 / f64::from(self.rate)),
            reached_limit,
        })
    }

    fn fail(&self, failure: Failure) {
        let _ =
            self.failure
                .compare_exchange(0, failure as u8, Ordering::AcqRel, Ordering::Acquire);
    }
}

fn sample_limit(rate: usize, channels: usize, seconds: usize) -> Result<usize, AudioError> {
    rate.checked_mul(channels)
        .and_then(|n| n.checked_mul(seconds))
        .filter(|&n| {
            n != 0
                && u32::try_from(n)
                    .ok()
                    .and_then(|n| n.checked_mul(4))
                    .and_then(|n| n.checked_add(60))
                    .is_some()
        })
        .ok_or(AudioError::InvalidConfig)
}

trait Normalize {
    fn normalize(&self) -> f32;
}
impl Normalize for f32 {
    fn normalize(&self) -> f32 {
        *self
    }
}
impl Normalize for i16 {
    fn normalize(&self) -> f32 {
        f32::from(*self) / 32768.0
    }
}
impl Normalize for u16 {
    fn normalize(&self) -> f32 {
        (f32::from(*self) - 32768.0) / 32768.0
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn input_lease_fences_a_previous_owner_without_opening_a_device() {
        let lease = super::InputLease::acquire().unwrap();
        assert!(matches!(
            super::InputLease::acquire(),
            Err(super::AudioError::InputBusy)
        ));
        drop(lease);
        assert!(super::InputLease::acquire().is_ok());
    }
    #[test]
    fn meter_drains_peak_without_changing_pcm_or_capture_status() {
        let state = super::Shared::new(100, 2).unwrap();
        let meter = state.meter.clone();
        state.push(&[0.25_f32, -0.5, 0.1, 0.2]);
        state.push(&[0.1_f32, -0.25]);
        assert_eq!(meter.take_peak(), 0.5);
        assert_eq!(meter.take_peak(), 0.0);
        assert_eq!(state.status().unwrap().duration.as_secs_f64(), 0.03);
        assert_eq!(
            state.finish().unwrap().samples,
            [0.25, -0.5, 0.1, 0.2, 0.1, -0.25]
        );
        state.push(&[1_f32, 1.]);
        assert_eq!(meter.take_peak(), 0.0);
    }

    use super::*;

    #[test]
    fn assessment_windows_are_owned_ordered_and_bounded_without_polling_the_buffer() {
        let (state, windows) = Shared::assessment(100, 2).unwrap();
        state.push(&[0.25_f32; 60]);
        let first = windows.try_recv().unwrap();
        assert_eq!(first.start_frame, 0);
        assert_eq!(first.recording.samples, [0.25; 60]);
        state.push(&[-0.5_f32; 180]);
        let next = windows.try_recv().unwrap();
        assert_eq!(next.start_frame, 30);
        assert_eq!(next.recording.samples, [-0.5; 180]);
        assert_eq!(first.recording.samples, [0.25; 60]);
        state.push(&[0.0_f32; 12_000]);
        assert!(state.status().unwrap().reached_limit);
        let recording = state.finish().unwrap();
        assert_eq!(recording.samples.len(), 12_000);
        assert_eq!(recording.sample_rate, 100);
    }

    #[test]
    fn assessment_publication_never_blocks_when_consumer_is_slow() {
        let (state, windows) = Shared::assessment(100, 1).unwrap();
        for _ in 0..200 {
            state.push(&[0.25_f32; 30]);
        }
        assert!(state.status().unwrap().reached_limit);
        assert_eq!(windows.try_iter().count(), 200);
        assert_eq!(state.finish().unwrap().samples.len(), 6_000);
    }

    #[test]
    fn slow_setup_does_not_consume_initial_no_sample_grace() {
        let state = Shared::new(1, 1).unwrap();
        assert!(matches!(state.status_at(10_000), Err(AudioError::Empty)));
        state.activate_at(10_000);
        assert!(matches!(state.status_at(14_999), Err(AudioError::Empty)));
        assert!(matches!(state.status_at(15_000), Err(AudioError::Stalled)));
    }

    #[test]
    fn activation_preserves_samples_and_failures_arriving_during_start() {
        let state = Shared::new(1, 1).unwrap();
        state.push(&[0.25_f32]);
        state.activate_at(10_000);
        assert!(matches!(state.status_at(10_000), Err(AudioError::Stalled)));
        assert!(matches!(state.finish(), Err(AudioError::Stalled)));

        let state = Shared::new(1, 1).unwrap();
        state.push(&[0.5_f32]);
        state.fail(Failure::Stream);
        state.activate_at(10_000);
        assert!(matches!(
            state.status_at(10_000),
            Err(AudioError::StreamFailed)
        ));
        assert!(matches!(state.finish(), Err(AudioError::StreamFailed)));

        let state = Shared::new(1, 1).unwrap();
        state.push(&[0.75_f32]);
        state.activate_at(1);
        assert_eq!(state.finish().unwrap().samples, [0.75]);
    }

    #[test]
    fn first_distinct_failure_wins_over_later_failure() {
        let state = Shared::new(1, 1).unwrap();
        state.fail(Failure::Stream);
        state.fail(Failure::InvalidSamples);
        assert!(matches!(state.status(), Err(AudioError::StreamFailed)));
        assert!(matches!(state.finish(), Err(AudioError::StreamFailed)));

        let state = Shared::new(1, 1).unwrap();
        state.fail(Failure::InvalidSamples);
        state.fail(Failure::Stream);
        assert!(matches!(state.status(), Err(AudioError::InvalidSamples)));
        assert!(matches!(state.finish(), Err(AudioError::InvalidSamples)));
    }

    #[test]
    fn finalization_waits_for_in_flight_producer_and_returns_owned_samples() {
        use std::sync::{Barrier, mpsc};

        struct GatedSample {
            entered: mpsc::Sender<()>,
            resume: mpsc::Receiver<()>,
        }
        impl Normalize for GatedSample {
            fn normalize(&self) -> f32 {
                self.entered.send(()).unwrap();
                self.resume.recv().unwrap();
                0.25
            }
        }

        let state = Arc::new(Shared::new(1, 1).unwrap());
        let (entered_tx, entered_rx) = mpsc::channel();
        let (resume_tx, resume_rx) = mpsc::channel();
        let producer = Arc::clone(&state);
        let producer_thread = std::thread::spawn(move || {
            producer.push(&[GatedSample {
                entered: entered_tx,
                resume: resume_rx,
            }]);
        });
        entered_rx.recv().unwrap();
        assert!(state.buffer.try_lock().is_err());

        let finalizer = Arc::clone(&state);
        let start = Arc::new(Barrier::new(2));
        let finalizer_start = Arc::clone(&start);
        let (done_tx, done_rx) = mpsc::channel();
        let finalizer_thread = std::thread::spawn(move || {
            finalizer_start.wait();
            done_tx.send(finalizer.finish()).unwrap();
        });
        start.wait();
        assert!(matches!(done_rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        resume_tx.send(()).unwrap();
        let recording = done_rx.recv().unwrap().unwrap();
        producer_thread.join().unwrap();
        finalizer_thread.join().unwrap();
        state.push(&[0.5_f32]);
        assert_eq!(recording.samples, [0.25]);
        recording.validate().unwrap();
        assert!(matches!(state.finish(), Err(AudioError::Closed)));
    }

    #[test]
    fn concurrent_polling_retains_every_sample() {
        let state = Arc::new(Shared::new(10, 2).unwrap());
        let producer = Arc::clone(&state);
        let thread = std::thread::spawn(move || {
            for _ in 0..1200 {
                producer.push(&[0.25_f32, -0.5]);
            }
        });
        while !thread.is_finished() {
            match state.status() {
                Ok(_) | Err(AudioError::Empty) => {}
                Err(error) => panic!("{error}"),
            }
            std::thread::yield_now();
        }
        thread.join().unwrap();
        let recording = state.finish().unwrap();
        assert_eq!(recording.samples, [0.25, -0.5].repeat(1200));
    }

    #[test]
    #[ignore = "device discovery only, no stream is opened"]
    fn discover_inputs_without_capture() {
        let host = cpal::default_host();
        let mut count = 0;
        for device in host.input_devices().expect("input enumeration failed") {
            count += 1;
            eprintln!(
                "input {count}: {:?}, {:?}",
                device.name(),
                device.default_input_config()
            );
        }
        eprintln!(
            "input count: {count}, default present: {}",
            host.default_input_device().is_some()
        );
    }

    #[test]
    #[ignore = "records the default microphone for two seconds only with explicit environment opt-in"]
    fn microphone_capture_opt_in() {
        assert_eq!(
            std::env::var("PITCHEE_MICROPHONE_TEST").as_deref(),
            Ok("1"),
            "set PITCHEE_MICROPHONE_TEST=1 to consent to microphone recording"
        );
        let capture = Capture::start().expect("could not start microphone");
        std::thread::sleep(Duration::from_secs(2));
        let status = capture.status().expect("microphone capture failed");
        assert!(status.duration > Duration::ZERO);
        let recording = capture.stop().expect("could not stop microphone");
        recording.validate().unwrap();
        eprintln!(
            "captured {} samples at {} hz with {} channels, nothing saved",
            recording.samples.len(),
            recording.sample_rate,
            recording.channels
        );
    }

    #[test]
    fn normalizes_signed_and_unsigned_endpoints() {
        let state = Shared::new(1, 1).unwrap();
        state.push(&[i16::MIN, 0, i16::MAX]);
        let recording = state.finish().unwrap();
        assert_eq!(recording.samples, [-1.0, 0.0, 32767.0 / 32768.0]);
        let state = Shared::new(1, 1).unwrap();
        state.push(&[u16::MIN, 32768, u16::MAX]);
        assert_eq!(
            state.finish().unwrap().samples,
            [-1.0, 0.0, 32767.0 / 32768.0]
        );
    }

    #[test]
    fn preserves_float_bits_and_rejects_invalid_floats() {
        let state = Shared::new(1, 1).unwrap();
        state.push(&[-1.0_f32, -0.0, 0.12345679, 1.0]);
        let samples = state.finish().unwrap().samples;
        assert_eq!(
            samples.iter().map(|s| s.to_bits()).collect::<Vec<_>>(),
            [-1.0_f32, -0.0, 0.12345679, 1.0].map(f32::to_bits)
        );
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.0001, -1.0001] {
            let state = Shared::new(1, 1).unwrap();
            state.push(&[0.0, invalid]);
            assert!(matches!(state.status(), Err(AudioError::InvalidSamples)));
            assert!(matches!(state.finish(), Err(AudioError::InvalidSamples)));
        }
    }

    #[test]
    fn retains_interleaving_and_frames_across_chunks() {
        let state = Shared::new(48_000, 2).unwrap();
        state.push(&[0.1_f32, 0.2, 0.3]);
        assert_eq!(
            state.status().unwrap().duration,
            Duration::from_secs_f64(1.0 / 48_000.0)
        );
        state.push(&[0.4_f32]);
        let recording = state.finish().unwrap();
        assert_eq!(recording.samples, [0.1, 0.2, 0.3, 0.4]);
        assert_eq!((recording.sample_rate, recording.channels), (48_000, 2));
        recording.validate().unwrap();
    }

    #[test]
    fn crossing_limit_keeps_exactly_120_seconds_of_frames() {
        let state = Shared::new(1, 2).unwrap();
        state.push(&[0.25_f32; 239]);
        state.push(&[-0.5_f32, 0.75, 0.75]);
        let capacity = state.buffer.lock().unwrap().samples.capacity();
        for _ in 0..5 {
            state.push(&[1.0_f32; 30]);
        }
        let status = state.status().unwrap();
        assert!(status.reached_limit);
        assert_eq!(status.duration, Duration::from_secs(120));
        assert_eq!(state.buffer.lock().unwrap().samples.capacity(), capacity);
        let recording = state.finish().unwrap();
        assert_eq!(recording.samples.len(), 240);
        assert_eq!(recording.samples[239], -0.5);
        recording.validate().unwrap();
    }

    #[test]
    fn exact_limit_is_reported_without_an_extra_callback() {
        let state = Shared::new(1, 1).unwrap();
        state.push(&[0.0_f32; 120]);
        assert!(state.status().unwrap().reached_limit);
        assert_eq!(state.finish().unwrap().samples.len(), 120);
    }

    #[test]
    fn rejects_invalid_and_overflowing_configurations() {
        for (rate, channels) in [(0, 1), (1, 0), (u32::MAX, 2), (48_000, u16::MAX)] {
            assert!(matches!(
                Shared::new(rate, channels),
                Err(AudioError::InvalidConfig)
            ));
        }
        assert!(sample_limit(usize::MAX, 2, 120).is_err());
        assert!(sample_limit(1, usize::MAX, 120).is_err());
        assert!(sample_limit(1, 1, usize::MAX).is_err());
        assert_eq!(sample_limit(48_000, 2, 120).unwrap(), 11_520_000);
    }

    #[test]
    fn empty_and_damaged_capture_are_recoverable() {
        let state = Shared::new(1, 2).unwrap();
        assert!(matches!(state.status(), Err(AudioError::Empty)));
        assert!(matches!(state.finish(), Err(AudioError::Empty)));
        let state = Shared::new(1, 2).unwrap();
        state.push(&[0.0_f32]);
        assert!(matches!(state.finish(), Err(AudioError::IncompleteFrame)));
    }

    #[test]
    fn stream_failure_is_sticky_and_never_returns_partial_success() {
        let state = Shared::new(1, 1).unwrap();
        state.push(&[0.25_f32]);
        state.fail(Failure::Stream);
        state.push(&[0.5_f32]);
        assert!(matches!(state.status(), Err(AudioError::StreamFailed)));
        assert!(matches!(state.finish(), Err(AudioError::StreamFailed)));
    }

    #[test]
    fn polling_never_takes_the_callback_lock_or_consumes_samples() {
        let state = Shared::new(1, 1).unwrap();
        state.push(&[0.25_f32]);
        let held = state.buffer.lock().unwrap();
        for _ in 0..100 {
            assert_eq!(state.status().unwrap().duration, Duration::from_secs(1));
        }
        drop(held);
        state.push(&[0.5_f32]);
        let recording = state.finish().unwrap();
        state.push(&[0.75_f32]);
        assert_eq!(recording.samples, [0.25, 0.5]);
        assert!(matches!(state.finish(), Err(AudioError::Closed)));
    }

    #[test]
    fn callback_contention_is_visible_instead_of_waiting_or_losing_data_silently() {
        let state = Shared::new(1, 1).unwrap();
        let held = state.buffer.lock().unwrap();
        state.push(&[0.25_f32]);
        drop(held);
        assert!(matches!(state.status(), Err(AudioError::CallbackBusy)));
        assert!(matches!(state.finish(), Err(AudioError::CallbackBusy)));
    }

    #[test]
    fn stale_capture_is_an_error_unless_limit_is_reached() {
        let state = Shared::new(1, 1).unwrap();
        state.push(&[0.25_f32]);
        assert!(matches!(state.status_at(5_001), Err(AudioError::Stalled)));
        assert!(matches!(state.finish(), Err(AudioError::Stalled)));
        let state = Shared::new(1, 1).unwrap();
        state.push(&[0.0_f32; 120]);
        assert!(state.status_at(10_000).unwrap().reached_limit);
    }
}
