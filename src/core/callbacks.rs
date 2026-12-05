use super::progress::{Progress, RawProgress};
use std::{
    error::Error,
    ffi::c_void,
    fmt,
    panic::{AssertUnwindSafe, catch_unwind},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CallbackError {
    Panic,
    NullProgress,
    InvalidFraction,
    NullVadInterval,
    InvalidVadInterval,
    Allocation,
}

impl fmt::Display for CallbackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Panic => "progress callback panicked",
            Self::NullProgress => "Core returned a null progress record",
            Self::InvalidFraction => "Core progress fraction must be finite and within [0, 1]",
            Self::NullVadInterval => "Core returned a null VAD interval",
            Self::InvalidVadInterval => "Core VAD interval must be finite, nonnegative and ordered",
            Self::Allocation => "cannot allocate VAD interval storage",
        })
    }
}

impl Error for CallbackError {}

/// owned source-timeline seconds in native delivery order, without clipping or merging
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VadInterval {
    pub start_seconds: f64,
    pub end_seconds: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct RawVadInterval {
    pub start_seconds: f64,
    pub end_seconds: f64,
}

pub(super) type ProgressCallback = Option<unsafe extern "C" fn(*const RawProgress, *mut c_void)>;
pub(super) type VadCallback = Option<unsafe extern "C" fn(*const RawVadInterval, *mut c_void)>;

pub(super) struct ProgressState<'a> {
    callback: Option<&'a mut dyn FnMut(Progress)>,
    pub error: Option<CallbackError>,
    panic_payload: Option<Box<dyn std::any::Any + Send>>,
}

impl<'a> ProgressState<'a> {
    pub fn new(callback: Option<&'a mut dyn FnMut(Progress)>) -> Self {
        Self {
            callback,
            error: None,
            panic_payload: None,
        }
    }

    pub fn native(&mut self) -> (ProgressCallback, *mut c_void) {
        if self.callback.is_some() {
            (Some(progress), (self as *mut Self).cast())
        } else {
            (None, std::ptr::null_mut())
        }
    }
}

impl Drop for ProgressState<'_> {
    fn drop(&mut self) {
        // the analyzer drops this state after native completion and JSON cleanup
        if let Some(payload) = self.panic_payload.take()
            && let Err(secondary) = catch_unwind(AssertUnwindSafe(|| drop(payload)))
        {
            // a second arbitrary destructor must never start another panic chain
            std::mem::forget(secondary);
        }
    }
}

// SAFETY: data points to a live stack state for this synchronous same-thread call
// native records are readable for the callback and Core never reenters the analyzer
unsafe extern "C" fn progress(record: *const RawProgress, data: *mut c_void) {
    if data.is_null() {
        return;
    }
    // SAFETY: the caller passes the matching exclusively borrowed stack state
    let state = unsafe { &mut *data.cast::<ProgressState<'_>>() };
    if state.error.is_some() {
        return;
    }
    if record.is_null() {
        state.error = Some(CallbackError::NullProgress);
        return;
    }
    // SAFETY: the trusted native callback supplies an aligned live record
    let record = unsafe { *record };
    if !record.fraction.is_finite() || !(0.0..=1.0).contains(&record.fraction) {
        state.error = Some(CallbackError::InvalidFraction);
        return;
    }
    if let Some(callback) = state.callback.as_mut() {
        let event = Progress {
            stage: record.stage.into(),
            completed: record.completed,
            total: record.total,
            fraction: record.fraction,
        };
        if let Err(payload) = catch_unwind(AssertUnwindSafe(|| callback(event))) {
            // defer arbitrary payload destructors until after leaving the C frame
            state.panic_payload = Some(payload);
            state.error = Some(CallbackError::Panic);
        }
    }
}

#[derive(Default)]
pub(super) struct VadState {
    pub intervals: Vec<VadInterval>,
    pub error: Option<CallbackError>,
}

// SAFETY: Core invokes this synchronously with a borrowed stack interval
pub(super) unsafe extern "C" fn vad(record: *const RawVadInterval, data: *mut c_void) {
    if data.is_null() {
        return;
    }
    // SAFETY: data is the exclusively borrowed VadState for the active call
    let state = unsafe { &mut *data.cast::<VadState>() };
    if state.error.is_some() {
        return;
    }
    if record.is_null() {
        state.error = Some(CallbackError::NullVadInterval);
        return;
    }
    // SAFETY: the trusted library supplies an aligned record live for this callback
    let record = unsafe { *record };
    if !record.start_seconds.is_finite()
        || !record.end_seconds.is_finite()
        || record.start_seconds < 0.0
        || record.end_seconds < record.start_seconds
    {
        state.error = Some(CallbackError::InvalidVadInterval);
        return;
    }
    if state.intervals.try_reserve(1).is_err() {
        state.error = Some(CallbackError::Allocation);
        return;
    }
    // reserved capacity makes this push nonallocating with no user code or drop hooks
    state.intervals.push(VadInterval {
        start_seconds: record.start_seconds,
        end_seconds: record.end_seconds,
    });
}
