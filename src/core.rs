//! bindings to Core cbee33f's `include/pitchee/pitchee.h` and `common.h`
//!
//! create and use each analyzer on the same worker thread. only load trusted
//! libraries: dynamic loading executes native code in this process
use libloading::Library;
mod options;
pub use options::{AnalyzerOptions, OptionsError, ScoreProfile, android_threads_for_processors};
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
// the progress pointer stays opaque because we always pass None for the callback
type ProgressCallback = Option<unsafe extern "C" fn(*const c_void, *mut c_void)>;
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

#[derive(Debug)]
pub enum CoreError {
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
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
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
        // all four signatures match its headers, and copied function pointers
        // stay private and are used only while this library is alive
        let (library, create, destroy, analyze, free) = unsafe {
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
            (library, create, destroy, analyze, free)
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
        let path = path_string(path)?;
        let mut json = ptr::null_mut();
        let mut error = [0; 4096];
        // SAFETY: unique access to the live analyzer. all buffers outlive this
        // synchronous call, with a typed profile and no callback or user data
        let status = unsafe {
            (self.analyze)(
                self.handle.as_ptr(),
                path.as_ptr(),
                profile as i32,
                None,
                ptr::null_mut(),
                &mut json,
                error.as_mut_ptr(),
                error.len(),
            )
        };
        // set up cleanup before checking status: an error can still return memory
        // Core's allocator must free it, even on invalid UTF-8 or an early return
        let guard = NonNull::new(json).map(|ptr| JsonGuard { ptr, owner: self });
        if status != 0 {
            return Err(status_error("WAV analysis", status, &error));
        }
        let guard = guard.ok_or(CoreError::UnexpectedNull("WAV analysis"))?;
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
