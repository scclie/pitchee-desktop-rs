//! workflow transitions only; callers handle audio capture and Core execution.
use crate::result::AnalysisResult;
use std::{error::Error, fmt, path::PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub enum AppState {
    Idle,
    Recording,
    Ready {
        recording_path: PathBuf,
    },
    Analyzing {
        recording_path: PathBuf,
    },
    Result {
        recording_path: PathBuf,
        result: AnalysisResult,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransitionError;

impl fmt::Display for TransitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Operation is not allowed in the current workflow state")
    }
}

impl Error for TransitionError {}

impl AppState {
    /// starts capture unless recording or analysis is already running.
    pub fn start_recording(&mut self) -> Result<(), TransitionError> {
        if matches!(self, Self::Recording | Self::Analyzing { .. }) {
            return Err(TransitionError);
        }
        *self = Self::Recording;
        Ok(())
    }

    /// call only after capture has finished writing the WAV at this path.
    pub fn stop_recording(&mut self, recording_path: PathBuf) -> Result<(), TransitionError> {
        if !matches!(self, Self::Recording) {
            return Err(TransitionError);
        }
        *self = Self::Ready { recording_path };
        Ok(())
    }

    pub fn analyze(&mut self) -> Result<(), TransitionError> {
        let Self::Ready { recording_path } = self else {
            return Err(TransitionError);
        };
        *self = Self::Analyzing {
            recording_path: recording_path.clone(),
        };
        Ok(())
    }

    pub fn finish_analysis(&mut self, result: AnalysisResult) -> Result<(), TransitionError> {
        let Self::Analyzing { recording_path } = self else {
            return Err(TransitionError);
        };
        *self = Self::Result {
            recording_path: recording_path.clone(),
            result,
        };
        Ok(())
    }

    pub fn fail(&mut self, message: String) -> Result<(), TransitionError> {
        if !matches!(self, Self::Recording | Self::Analyzing { .. }) {
            return Err(TransitionError);
        }
        *self = Self::Error { message };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result() -> AnalysisResult {
        AnalysisResult::parse(include_str!("../tests/fixtures/result.json")).unwrap()
    }

    #[test]
    fn analysis_requires_a_stopped_recording_and_rejects_duplicate_requests() {
        let mut state = AppState::Idle;
        assert!(state.analyze().is_err());
        assert_eq!(state, AppState::Idle);
        state.start_recording().unwrap();
        assert!(state.analyze().is_err());
        assert_eq!(state, AppState::Recording);
        state.stop_recording("clip.wav".into()).unwrap();
        assert_eq!(
            state,
            AppState::Ready {
                recording_path: "clip.wav".into()
            }
        );
        state.analyze().unwrap();
        assert_eq!(
            state,
            AppState::Analyzing {
                recording_path: "clip.wav".into()
            }
        );
        assert!(state.analyze().is_err());
        assert!(state.start_recording().is_err());
        state.finish_analysis(result()).unwrap();
        assert_eq!(
            state,
            AppState::Result {
                recording_path: "clip.wav".into(),
                result: result()
            }
        );
        assert!(state.analyze().is_err());
        state.start_recording().unwrap();
        assert_eq!(state, AppState::Recording);
    }

    #[test]
    fn invalid_stop_or_completion_preserves_state() {
        let mut state = AppState::Idle;
        assert!(state.stop_recording("clip.wav".into()).is_err());
        assert!(state.finish_analysis(result()).is_err());
        assert_eq!(state, AppState::Idle);
        state.start_recording().unwrap();
        assert!(state.start_recording().is_err());
        assert!(state.finish_analysis(result()).is_err());
        assert_eq!(state, AppState::Recording);
    }

    #[test]
    fn capture_and_analysis_errors_allow_recording_again() {
        for analyzing in [false, true] {
            let mut state = AppState::Idle;
            assert!(state.fail("unexpected".into()).is_err());
            state.start_recording().unwrap();
            if analyzing {
                state.stop_recording("clip.wav".into()).unwrap();
                state.analyze().unwrap();
            }
            state.fail("device or Core failed".into()).unwrap();
            assert_eq!(
                state,
                AppState::Error {
                    message: "device or Core failed".into()
                }
            );
            assert!(state.analyze().is_err());
            state.start_recording().unwrap();
            assert_eq!(state, AppState::Recording);
        }
    }
}
