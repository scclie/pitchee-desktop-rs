//! bindings to Core cbee33f's `include/pitchee/pitchee.h` and `common.h`
//!
//! create and use each analyzer on the same worker thread. only load trusted
//! libraries: dynamic loading executes native code in this process
use libloading::Library;
mod live;
mod options;
mod pcm;
pub use live::{LiveOutput, LivePitch, NativeLive, SpectrumFrame};
pub use pcm::{Pcm, PcmError};
#[cfg(test)]
mod abi_tests;
mod callbacks;
mod progress;
pub use callbacks::{CallbackError, VadInterval};
use callbacks::{ProgressCallback, ProgressState, VadCallback, VadState};
pub use options::{AnalyzerOptions, OptionsError, ScoreProfile, android_threads_for_processors};
pub use progress::{Progress, ProgressStage};
use std::{
    error::Error,
    ffi::{CStr, CString, c_char, c_void},
    fmt,
    marker::PhantomData,
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr::{self, NonNull},
    rc::Rc,
};

type Create = unsafe extern "C" fn(
    *const c_char,
    i32,
    i32,
    f32,
    f32,
    f32,
    *mut *mut c_void,
    *mut c_char,
    usize,
) -> i32;
type Destroy = unsafe extern "C" fn(*mut c_void);
type AnalyzeWav = unsafe extern "C" fn(
    *mut c_void,
    *const c_char,
    i32,
    ProgressCallback,
    *mut c_void,
    *mut *mut c_char,
    *mut c_char,
    usize,
) -> i32;
type StringFree = unsafe extern "C" fn(*mut c_char);
type AnalyzePcm = unsafe extern "C" fn(
    *mut c_void,
    *const f32,
    usize,
    i32,
    i32,
    i32,
    ProgressCallback,
    *mut c_void,
    *mut *mut c_char,
    *mut c_char,
    usize,
) -> i32;
type DetectVad = unsafe extern "C" fn(
    *mut c_void,
    *const f32,
    usize,
    i32,
    i32,
    VadCallback,
    *mut c_void,
    *mut c_char,
    usize,
) -> i32;

#[derive(Debug)]
pub enum CoreError {
    Live(&'static str),
    MissingLibraryPath,
    InteriorNul(std::ffi::NulError),
    Library(libloading::Error),
    Status {
        operation: &'static str,
        code: i32,
        message: String,
    },
    UnexpectedNull(&'static str),
    InvalidUtf8(std::str::Utf8Error),
    Callback(CallbackError),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Live(message) => f.write_str(message),
            Self::MissingLibraryPath => {
                write!(f, "PITCHEE_CORE_LIBRARY must name the pinned Core library")
            }
            Self::InteriorNul(_) => write!(f, "Core paths cannot contain NUL bytes"),
            Self::Library(error) => write!(f, "cannot load Core library or symbols: {error}"),
            Self::Status {
                operation,
                code,
                message,
            } => write!(f, "Core {operation} failed ({code}): {message}"),
            Self::UnexpectedNull(operation) => {
                write!(f, "Core {operation} succeeded with a null output")
            }
            Self::InvalidUtf8(error) => write!(f, "Core returned invalid UTF-8 JSON: {error}"),
            Self::Callback(error) => write!(f, "Core callback failed: {error}"),
        }
    }
}

impl Error for CoreError {}

/// owns the native analyzer and its library, with each analyzer confined to one thread
///
/// ```compile_fail
/// use pitchee_desktop_rs::core::Analyzer;
/// fn require_send<T: Send>() {}
/// require_send::<Analyzer>();
/// ```
/// ```compile_fail
/// use pitchee_desktop_rs::core::Analyzer;
/// fn require_sync<T: Sync>() {}
/// require_sync::<Analyzer>();
/// ```
pub struct Analyzer {
    handle: NonNull<c_void>,
    destroy: Destroy,
    analyze: AnalyzeWav,
    analyze_pcm: AnalyzePcm,
    detect_vad: DetectVad,
    free: StringFree,
    _thread_confined: PhantomData<Rc<()>>,
    // keep this alive until Drop destroys the handle, and never let function pointers escape
    _library: Library,
}

impl Analyzer {
    /// loads the library named by `PITCHEE_CORE_LIBRARY`, usually set by the Nix wrapper
    pub fn new(models: &Path) -> Result<Self, CoreError> {
        Self::new_with_options(models, AnalyzerOptions::legacy())
    }

    /// loads the configured trusted library with validated creation-time settings
    pub fn new_with_options(models: &Path, options: AnalyzerOptions) -> Result<Self, CoreError> {
        let library =
            std::env::var_os("PITCHEE_CORE_LIBRARY").ok_or(CoreError::MissingLibraryPath)?;
        Self::with_library_path_and_options(Path::new(&library), models, options)
    }

    /// the caller must choose a trusted build with the pinned ABI
    pub fn with_library_path(library: &Path, models: &Path) -> Result<Self, CoreError> {
        Self::with_library_path_and_options(library, models, AnalyzerOptions::legacy())
    }

    /// the library must implement the pinned ABI, coreml stays disabled
    pub fn with_library_path_and_options(
        library: &Path,
        models: &Path,
        options: AnalyzerOptions,
    ) -> Result<Self, CoreError> {
        // reject interior NULs in either Unix path before dlopen can run native code
        let _library_path = path_string(library)?;
        let models = path_string(models)?;
        // SAFETY: the configured trusted library implements the pinned C ABI
        // signatures match its headers, and copied function pointers
        // stay private and are used only while this library is alive
        let (library, create, destroy, analyze, analyze_pcm, detect_vad, free) = unsafe {
            let library = Library::new(library).map_err(CoreError::Library)?;
            let create = *library
                .get::<Create>(b"pitchee_analyzer_create\0")
                .map_err(CoreError::Library)?;
            let destroy = *library
                .get::<Destroy>(b"pitchee_analyzer_destroy\0")
                .map_err(CoreError::Library)?;
            let analyze = *library
                .get::<AnalyzeWav>(b"pitchee_analyze_wav_file\0")
                .map_err(CoreError::Library)?;
            let free = *library
                .get::<StringFree>(b"pitchee_string_free\0")
                .map_err(CoreError::Library)?;
            let analyze_pcm = *library
                .get::<AnalyzePcm>(b"pitchee_analyze_pcm\0")
                .map_err(CoreError::Library)?;
            let detect_vad = *library
                .get::<DetectVad>(b"pitchee_analyzer_detect_vad\0")
                .map_err(CoreError::Library)?;
            (
                library,
                create,
                destroy,
                analyze,
                analyze_pcm,
                detect_vad,
                free,
            )
        };
        let mut handle = ptr::null_mut();
        let mut error = [0; 4096];
        // SAFETY: input CString, output pointer and bounded writable error buffer
        // live through the synchronous call. Core owns the returned allocation
        let status = unsafe {
            create(
                models.as_ptr(),
                options.threads(),
                0,
                options.min_f0_hz(),
                options.max_f0_hz(),
                options.min_confidence(),
                &mut handle,
                error.as_mut_ptr(),
                error.len(),
            )
        };
        if status != 0 {
            // pinned Core leaves handle null on failure, but don't leak if a
            // library hands back an owned handle alongside an error anyway
            if !handle.is_null() {
                // SAFETY: non-null output is owned and library is still live
                unsafe { destroy(handle) };
            }
            return Err(status_error("initialization", status, &error));
        }
        let handle = NonNull::new(handle).ok_or(CoreError::UnexpectedNull("initialization"))?;
        Ok(Self {
            handle,
            destroy,
            analyze,
            analyze_pcm,
            detect_vad,
            free,
            _thread_confined: PhantomData,
            _library: library,
        })
    }

    pub fn analyze_wav(&mut self, path: &Path) -> Result<String, CoreError> {
        self.analyze_wav_with_profile(path, ScoreProfile::Feminization)
    }

    /// reuses this analyzer when switching profiles, without changing its options
    pub fn analyze_wav_with_profile(
        &mut self,
        path: &Path,
        profile: ScoreProfile,
    ) -> Result<String, CoreError> {
        self.analyze_wav_with_progress(path, profile, None)
    }

    /// progress borrows the closure on this thread until native completion
    /// the first callback failure wins over native status, null output and UTF-8 errors
    /// later callbacks are skipped and every native JSON allocation is freed before return
    /// unwind panics are caught inside C callbacks, payload cleanup is deferred until after JSON cleanup
    /// a panic from payload cleanup is caught and its secondary payload is forgotten
    /// abort builds and aborting panic hooks cannot recover
    pub fn analyze_wav_with_progress(
        &mut self,
        path: &Path,
        profile: ScoreProfile,
        progress: Option<&mut dyn FnMut(Progress)>,
    ) -> Result<String, CoreError> {
        let path = path_string(path)?;
        let mut state = ProgressState::new(progress);
        let (callback, data) = state.native();
        let mut json = ptr::null_mut();
        let mut error = [0; 4096];
        // SAFETY: unique access to the live analyzer. all buffers outlive this
        // synchronous call, with stack callback state and a typed profile
        let status = unsafe {
            (self.analyze)(
                self.handle.as_ptr(),
                path.as_ptr(),
                profile as i32,
                callback,
                data,
                &mut json,
                error.as_mut_ptr(),
                error.len(),
            )
        };
        self.finish_json("WAV analysis", status, json, &error, state.error)
    }

    /// forwards validated samples unchanged, native Core performs channel averaging and resampling
    /// progress follows the borrowing and error precedence of analyze_wav_with_progress
    pub fn analyze_pcm(
        &mut self,
        pcm: Pcm<'_>,
        profile: ScoreProfile,
        progress: Option<&mut dyn FnMut(Progress)>,
    ) -> Result<String, CoreError> {
        let mut state = ProgressState::new(progress);
        let (callback, data) = state.native();
        let mut json = ptr::null_mut();
        let mut error = [0; 4096];
        // SAFETY: validated samples and exclusive stack state outlive the synchronous call
        let status = unsafe {
            (self.analyze_pcm)(
                self.handle.as_ptr(),
                pcm.samples().as_ptr(),
                pcm.samples().len(),
                pcm.sample_rate(),
                pcm.channels(),
                profile as i32,
                callback,
                data,
                &mut json,
                error.as_mut_ptr(),
                error.len(),
            )
        };
        self.finish_json("PCM analysis", status, json, &error, state.error)
    }

    /// copies native source-timeline intervals, empty success means no detected speech
    /// the first callback failure wins over native status and discards all partial intervals
    pub fn detect_vad(&mut self, pcm: Pcm<'_>) -> Result<Vec<VadInterval>, CoreError> {
        let mut state = VadState::default();
        let mut error = [0; 4096];
        // SAFETY: samples and exclusive collector live through synchronous same-thread callbacks
        let status = unsafe {
            (self.detect_vad)(
                self.handle.as_ptr(),
                pcm.samples().as_ptr(),
                pcm.samples().len(),
                pcm.sample_rate(),
                pcm.channels(),
                Some(callbacks::vad),
                (&mut state as *mut VadState).cast(),
                error.as_mut_ptr(),
                error.len(),
            )
        };
        if let Some(error) = state.error {
            return Err(CoreError::Callback(error));
        }
        if status != 0 {
            return Err(status_error("VAD detection", status, &error));
        }
        Ok(state.intervals)
    }

    fn finish_json(
        &self,
        operation: &'static str,
        status: i32,
        json: *mut c_char,
        error: &[c_char],
        callback_error: Option<CallbackError>,
    ) -> Result<String, CoreError> {
        // set up cleanup before checking status: an error can still return memory
        // Core's allocator must free it, even on invalid UTF-8 or an early return
        let guard = NonNull::new(json).map(|ptr| JsonGuard { ptr, owner: self });
        if let Some(error) = callback_error {
            return Err(CoreError::Callback(error));
        }
        if status != 0 {
            return Err(status_error(operation, status, error));
        }
        let guard = guard.ok_or(CoreError::UnexpectedNull(operation))?;
        // SAFETY: successful Core output is a NUL-terminated string, borrowed
        // only until guard drops. Rust copies it and never frees Core memory
        let text = unsafe { CStr::from_ptr(guard.ptr.as_ptr()) };
        Ok(text.to_str().map_err(CoreError::InvalidUtf8)?.to_owned())
    }
}

impl Drop for Analyzer {
    fn drop(&mut self) {
        // SAFETY: unique owned handle, destroyed exactly once before library
        unsafe { (self.destroy)(self.handle.as_ptr()) };
    }
}

struct JsonGuard<'a> {
    ptr: NonNull<c_char>,
    owner: &'a Analyzer,
}

impl Drop for JsonGuard<'_> {
    fn drop(&mut self) {
        // SAFETY: unique Core string, and owner keeps the allocator code loaded
        unsafe { (self.owner.free)(self.ptr.as_ptr()) };
    }
}

fn path_string(path: &Path) -> Result<CString, CoreError> {
    CString::new(path.as_os_str().as_bytes()).map_err(CoreError::InteriorNul)
}

fn status_error(operation: &'static str, code: i32, buffer: &[c_char]) -> CoreError {
    // stay inside the buffer even if Core forgot the NUL terminator
    let bytes: Vec<u8> = buffer
        .iter()
        .take_while(|&&byte| byte != 0)
        .map(|&byte| byte as u8)
        .collect();
    CoreError::Status {
        operation,
        code,
        message: String::from_utf8_lossy(&bytes).into_owned(),
    }
}
