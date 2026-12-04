use std::{error::Error, fmt};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ScoreProfile {
    Feminization = 0,
    Masculinization = 1,
}

impl ScoreProfile {
    pub const fn json_name(self) -> &'static str {
        match self {
            Self::Feminization => "feminization",
            Self::Masculinization => "masculinization",
        }
    }
}

/// validated creation-time settings, explicit thread requests are not capped by host cpu count
///
/// ```compile_fail
/// use pitchee_desktop_rs::core::AnalyzerOptions;
/// let options = AnalyzerOptions { threads: 0, min_f0_hz: 0.0, max_f0_hz: 0.0, min_confidence: 0.0 };
/// ```
/// ```compile_fail
/// use pitchee_desktop_rs::core::AnalyzerOptions;
/// let mut options = AnalyzerOptions::legacy();
/// options.threads = 0;
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnalyzerOptions {
    threads: i32,
    min_f0_hz: f32,
    max_f0_hz: f32,
    min_confidence: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionsError {
    Threads,
    Frequency,
    FrequencyGap,
    Confidence,
}

impl fmt::Display for OptionsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Threads => "threads must be in 1..=8",
            Self::Frequency => "F0 bounds must be finite and in 50..=1000 Hz",
            Self::FrequencyGap => "maximum F0 must be at least 20 Hz above minimum F0",
            Self::Confidence => "confidence must be finite and in 0.3..=0.99",
        })
    }
}

impl Error for OptionsError {}

impl AnalyzerOptions {
    /// rejects nonfinite and out-of-range values before library or model loading
    /// accepts threads 1..=8, F0 50..=1000 Hz with a 20 Hz gap and confidence 0.3..=0.99
    pub fn new(
        threads: i32,
        min_f0_hz: f32,
        max_f0_hz: f32,
        min_confidence: f32,
    ) -> Result<Self, OptionsError> {
        if !(1..=8).contains(&threads) {
            return Err(OptionsError::Threads);
        }
        if !min_f0_hz.is_finite()
            || !max_f0_hz.is_finite()
            || !(50.0..=1000.0).contains(&min_f0_hz)
            || !(50.0..=1000.0).contains(&max_f0_hz)
        {
            return Err(OptionsError::Frequency);
        }
        if max_f0_hz < min_f0_hz + 20.0 {
            return Err(OptionsError::FrequencyGap);
        }
        if !min_confidence.is_finite() || !(0.3..=0.99).contains(&min_confidence) {
            return Err(OptionsError::Confidence);
        }
        Ok(Self {
            threads,
            min_f0_hz,
            max_f0_hz,
            min_confidence,
        })
    }

    /// preserves existing callers' two threads and 75–600 Hz range
    pub const fn legacy() -> Self {
        Self {
            threads: 2,
            min_f0_hz: 75.0,
            max_f0_hz: 600.0,
            min_confidence: 0.9,
        }
    }

    /// opt-in 75–350 Hz policy with host-derived threads and a one-thread discovery fallback
    pub fn android_defaults() -> Self {
        Self {
            threads: android_threads_for_processors(
                std::thread::available_parallelism().map_or(1, usize::from),
            ),
            max_f0_hz: 350.0,
            ..Self::legacy()
        }
    }

    pub const fn threads(self) -> i32 {
        self.threads
    }
    pub const fn min_f0_hz(self) -> f32 {
        self.min_f0_hz
    }
    pub const fn max_f0_hz(self) -> f32 {
        self.max_f0_hz
    }
    pub const fn min_confidence(self) -> f32 {
        self.min_confidence
    }
}

/// floor of three quarters of processors, bounded to 1..=min(processors, 8)
/// zero processors uses one thread
pub fn android_threads_for_processors(processors: usize) -> i32 {
    let three_quarters = (processors / 4) * 3 + (processors % 4) * 3 / 4;
    three_quarters.clamp(1, processors.clamp(1, 8)) as i32
}
