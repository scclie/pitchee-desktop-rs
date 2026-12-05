use std::{error::Error, fmt};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PcmError {
    Empty,
    SampleRate,
    Channels,
    PartialFrame,
    Sample,
}

impl fmt::Display for PcmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "PCM samples must not be empty",
            Self::SampleRate => "PCM sample rate must be a positive int32",
            Self::Channels => "PCM channel count must be a positive int32",
            Self::PartialFrame => "PCM samples must contain complete interleaved frames",
            Self::Sample => "PCM samples must be finite and within [-1, 1]",
        })
    }
}

impl Error for PcmError {}

/// validated borrowed interleaved samples, with no clipping or resampling
#[derive(Clone, Copy, Debug)]
pub struct Pcm<'a> {
    samples: &'a [f32],
    sample_rate: i32,
    channels: i32,
}

impl<'a> Pcm<'a> {
    /// sample count includes every channel, native Core averages channels when resampling
    pub fn new(samples: &'a [f32], sample_rate: u32, channels: u32) -> Result<Self, PcmError> {
        if samples.is_empty() {
            return Err(PcmError::Empty);
        }
        let sample_rate = i32::try_from(sample_rate)
            .ok()
            .filter(|&v| v > 0)
            .ok_or(PcmError::SampleRate)?;
        let channels = i32::try_from(channels)
            .ok()
            .filter(|&v| v > 0)
            .ok_or(PcmError::Channels)?;
        if !samples.len().is_multiple_of(channels as usize) {
            return Err(PcmError::PartialFrame);
        }
        if samples
            .iter()
            .any(|v| !v.is_finite() || !(-1.0..=1.0).contains(v))
        {
            return Err(PcmError::Sample);
        }
        Ok(Self {
            samples,
            sample_rate,
            channels,
        })
    }

    pub fn samples(self) -> &'a [f32] {
        self.samples
    }
    pub fn sample_rate(self) -> i32 {
        self.sample_rate
    }
    pub fn channels(self) -> i32 {
        self.channels
    }
}
