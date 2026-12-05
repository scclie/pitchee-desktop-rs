pub const SOURCE_SAMPLE_RATE: u64 = 16_000;
pub const SOURCE_CHUNK_FRAMES: u64 = 400;
pub const VAD_STEP_MILLIS: u64 = 300;
pub const VAD_WINDOW_MILLIS: u64 = 900;
pub const VAD_WINDOW_SECONDS: f64 = VAD_WINDOW_MILLIS as f64 / 1000.0;
pub const MERGE_EPSILON_SECONDS: f64 = 0.001;
pub const MINIMUM_RECORDING_SECONDS: u64 = 5;
pub const MINIMUM_SPEECH_SECONDS: f64 = 5.0;
pub const MAX_RECORDING_SECONDS: u64 = 60;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeechInterval {
    pub start_seconds: f64,
    pub end_seconds: f64,
}

#[derive(Debug, Default)]
pub struct SpeechIntervalTracker {
    intervals: Vec<SpeechInterval>,
}

impl SpeechIntervalTracker {
    pub fn intervals(&self) -> &[SpeechInterval] {
        &self.intervals
    }

    pub fn total_seconds(&self) -> f64 {
        self.intervals
            .iter()
            .map(|interval| interval.end_seconds - interval.start_seconds)
            .sum()
    }

    /// finite negative spans retain source semantics and bridged gaps count as speech
    pub fn add(&mut self, start_seconds: f64, end_seconds: f64) -> f64 {
        if !start_seconds.is_finite() || !end_seconds.is_finite() || end_seconds <= start_seconds {
            return self.total_seconds();
        }
        self.intervals.push(SpeechInterval {
            start_seconds,
            end_seconds,
        });
        self.intervals
            .sort_by(|a, b| a.start_seconds.total_cmp(&b.start_seconds));
        let mut merged_count = 0;
        for index in 0..self.intervals.len() {
            let candidate = self.intervals[index];
            if merged_count == 0
                || candidate.start_seconds
                    > self.intervals[merged_count - 1].end_seconds + MERGE_EPSILON_SECONDS
            {
                self.intervals[merged_count] = candidate;
                merged_count += 1;
            } else {
                let previous = &mut self.intervals[merged_count - 1];
                previous.end_seconds = previous.end_seconds.max(candidate.end_seconds);
            }
        }
        self.intervals.truncate(merged_count);
        self.total_seconds()
    }

    pub fn clear(&mut self) {
        self.intervals.clear();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimingError {
    InvalidSampleRate,
    FrameOverflow,
    InvalidSpeechSeconds,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameWindow {
    pub start_frame: u64,
    pub end_frame: u64,
}

#[derive(Debug)]
pub struct VadWindowPlanner {
    sample_rate: u64,
    step_frames: u64,
    window_frames: u64,
    captured_frames: u64,
    step_remainder: u64,
}

impl VadWindowPlanner {
    /// rate times each millisecond duration must fit u64 and derive nonzero frames
    pub fn new(sample_rate: u64) -> Result<Self, TimingError> {
        let step_frames = sample_rate
            .checked_mul(VAD_STEP_MILLIS)
            .map(|frames| frames / 1000)
            .filter(|&frames| frames > 0)
            .ok_or(TimingError::InvalidSampleRate)?;
        let window_frames = sample_rate
            .checked_mul(VAD_WINDOW_MILLIS)
            .map(|frames| frames / 1000)
            .filter(|&frames| frames > 0)
            .ok_or(TimingError::InvalidSampleRate)?;
        Ok(Self {
            sample_rate,
            step_frames,
            window_frames,
            captured_frames: 0,
            step_remainder: 0,
        })
    }

    /// input counts complete PCM frames after channel deinterleaving or frame validation
    /// crossed hops within one chunk share the same source payload and coalesce here
    /// bounds end at the actual chunk end and overflow leaves all state unchanged
    pub fn ingest_frames(&mut self, frames: u64) -> Result<Option<FrameWindow>, TimingError> {
        let captured_frames = self
            .captured_frames
            .checked_add(frames)
            .ok_or(TimingError::FrameOverflow)?;
        let since_last = self
            .step_remainder
            .checked_add(frames)
            .ok_or(TimingError::FrameOverflow)?;
        self.captured_frames = captured_frames;
        self.step_remainder = since_last % self.step_frames;
        Ok(if since_last >= self.step_frames {
            self.force_snapshot()
        } else {
            None
        })
    }

    pub fn captured_frames(&self) -> u64 {
        self.captured_frames
    }

    /// a nonempty final suffix is returned even when already emitted
    /// forcing does not consume the hop remainder
    pub fn force_snapshot(&self) -> Option<FrameWindow> {
        (self.captured_frames > 0).then(|| FrameWindow {
            start_frame: self.captured_frames - self.captured_frames.min(self.window_frames),
            end_frame: self.captured_frames,
        })
    }

    pub fn snapshot_seconds(&self) -> Option<(f64, f64)> {
        self.force_snapshot().map(|window| {
            (
                window.start_frame as f64 / self.sample_rate as f64,
                window.end_frame as f64 / self.sample_rate as f64,
            )
        })
    }

    pub fn reset(&mut self) {
        self.captured_frames = 0;
        self.step_remainder = 0;
    }
}

#[derive(Debug)]
pub struct AssessmentPolicy {
    sample_rate: u64,
    minimum_frames: u64,
    maximum_frames: u64,
}

impl AssessmentPolicy {
    pub fn new(sample_rate: u64) -> Result<Self, TimingError> {
        if sample_rate == 0 {
            return Err(TimingError::InvalidSampleRate);
        }
        let minimum_frames = sample_rate
            .checked_mul(MINIMUM_RECORDING_SECONDS)
            .ok_or(TimingError::InvalidSampleRate)?;
        let maximum_frames = sample_rate
            .checked_mul(MAX_RECORDING_SECONDS)
            .ok_or(TimingError::InvalidSampleRate)?;
        Ok(Self {
            sample_rate,
            minimum_frames,
            maximum_frames,
        })
    }

    /// final elapsed time includes any capture chunk overshoot
    pub fn elapsed_seconds(&self, frames: u64) -> f64 {
        frames as f64 / self.sample_rate as f64
    }

    pub fn should_auto_stop(&self, frames: u64) -> bool {
        frames >= self.maximum_frames
    }

    /// caller stops capture then queues the forced final snapshot then drains accepted VAD results
    /// call only after that sequence completes and omit failed VAD windows from the tracker
    /// finite source coordinates can still overflow the accumulated speech duration
    pub fn finish_eligible(&self, frames: u64, speech_seconds: f64) -> Result<bool, TimingError> {
        if !speech_seconds.is_finite() || speech_seconds < 0.0 {
            return Err(TimingError::InvalidSpeechSeconds);
        }
        Ok(frames >= self.minimum_frames && speech_seconds >= MINIMUM_SPEECH_SECONDS)
    }
}
