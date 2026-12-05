/// native stage identity without an invented overall percentage
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProgressStage {
    LoadingAudio,
    ResamplingAudio,
    AnalyzingF0,
    DetectingSpeech,
    PreparingVfpWindows,
    ExtractingVfpEmbeddings,
    ClassifyingVfpWindows,
    PreparingNaturalnessWindows,
    ExtractingNaturalnessEmbeddings,
    ScoringNaturalnessWindows,
    CalculatingScores,
    SerializingResult,
    Completed,
    PreparingVoiceHealth,
    ExtractingVoiceHealthEmbeddings,
    ScoringVoiceHealth,
    Unknown(i32),
}

impl From<i32> for ProgressStage {
    fn from(value: i32) -> Self {
        match value {
            0 => Self::LoadingAudio,
            1 => Self::ResamplingAudio,
            2 => Self::AnalyzingF0,
            3 => Self::DetectingSpeech,
            4 => Self::PreparingVfpWindows,
            5 => Self::ExtractingVfpEmbeddings,
            6 => Self::ClassifyingVfpWindows,
            7 => Self::PreparingNaturalnessWindows,
            8 => Self::ExtractingNaturalnessEmbeddings,
            9 => Self::ScoringNaturalnessWindows,
            10 => Self::CalculatingScores,
            11 => Self::SerializingResult,
            12 => Self::Completed,
            13 => Self::PreparingVoiceHealth,
            14 => Self::ExtractingVoiceHealthEmbeddings,
            15 => Self::ScoringVoiceHealth,
            other => Self::Unknown(other),
        }
    }
}

/// copied stage-local progress, fraction is finite and within 0..=1
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    pub stage: ProgressStage,
    pub completed: u64,
    pub total: u64,
    pub fraction: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct RawProgress {
    pub stage: i32,
    pub completed: u64,
    pub total: u64,
    pub fraction: f64,
}
