use super::{Analyzer, CoreError, Pcm, status_error};
use std::{
    ffi::{c_char, c_void},
    marker::PhantomData,
    ptr::{self, NonNull},
};

#[derive(Clone, Debug, PartialEq)]
pub struct LivePitch {
    pub seconds: f64,
    pub hz: Option<f32>,
    pub confidence: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SpectrumFrame {
    pub seconds: f64,
    pub magnitudes: Vec<f32>,
    pub first_bin: usize,
    pub bin_hz: f32,
    pub peak_hz: f32,
    pub centroid_hz: f32,
    pub rolloff_hz: f32,
    pub flatness: f32,
}
#[derive(Default)]
pub struct LiveOutput {
    pub pitch: Vec<LivePitch>,
    pub spectrum: Option<SpectrumFrame>,
}

#[repr(C)]
struct Options {
    size: u32,
    version: u32,
    context: i32,
    hop: i32,
    rate: f64,
    start: f64,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct RawPitch {
    seconds: f64,
    hz: f32,
    confidence: f32,
    voiced: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct SpectrumOptions {
    fft: i32,
    hop: i32,
    min: i32,
    max: i32,
    value: i32,
    smoothing: f32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct RawSpectrum {
    seconds: f64,
    magnitudes: *const f32,
    count: usize,
    first: usize,
    bin_hz: f32,
    peak: f32,
    centroid: f32,
    rolloff: f32,
    flatness: f32,
}

type PitchCallback = Option<unsafe extern "C" fn(*const RawPitch, *mut c_void)>;
type SpectrumCallback = Option<unsafe extern "C" fn(*const RawSpectrum, *mut c_void)>;
type CreatePitch =
    unsafe extern "C" fn(*mut c_void, *const Options, *mut *mut c_void, *mut c_char, usize) -> i32;
type CreateSpectrum =
    unsafe extern "C" fn(*const SpectrumOptions, *mut *mut c_void, *mut c_char, usize) -> i32;
type ProcessPitch = unsafe extern "C" fn(
    *mut c_void,
    *const f32,
    usize,
    PitchCallback,
    *mut c_void,
    *mut c_char,
    usize,
) -> i32;
type ProcessSpectrum = unsafe extern "C" fn(
    *mut c_void,
    *const f32,
    usize,
    SpectrumCallback,
    *mut c_void,
    *mut c_char,
    usize,
) -> i32;
type Destroy = unsafe extern "C" fn(*mut c_void);

/// exclusively borrows its owner so neither analyzer nor library can outlive the stream
/// ```compile_fail
/// fn require_send<T: Send>() {}
/// require_send::<pitchee_desktop_rs::core::NativeLive<'static>>();
/// ```
pub struct NativeLive<'a> {
    pitch: NonNull<c_void>,
    spectrum: NonNull<c_void>,
    process_pitch: ProcessPitch,
    process_spectrum: ProcessSpectrum,
    destroy_pitch: Destroy,
    destroy_spectrum: Destroy,
    _owner: PhantomData<&'a mut Analyzer>,
}

impl Analyzer {
    pub fn realtime(&mut self, output_rate: f64) -> Result<NativeLive<'_>, CoreError> {
        if !output_rate.is_finite() || !(1. ..=100.).contains(&output_rate) {
            return Err(CoreError::Live("invalid realtime output rate"));
        }
        // SAFETY: symbols have the pinned header signatures and the returned stream borrows this library
        let (
            create_pitch,
            create_spectrum,
            destroy_pitch,
            destroy_spectrum,
            process_pitch,
            process_spectrum,
        ) = unsafe {
            (
                *self
                    ._library
                    .get::<CreatePitch>(b"pitchee_realtime_f0_create_with_options\0")
                    .map_err(CoreError::Library)?,
                *self
                    ._library
                    .get::<CreateSpectrum>(b"pitchee_spectrum_create\0")
                    .map_err(CoreError::Library)?,
                *self
                    ._library
                    .get::<Destroy>(b"pitchee_realtime_f0_destroy\0")
                    .map_err(CoreError::Library)?,
                *self
                    ._library
                    .get::<Destroy>(b"pitchee_spectrum_destroy\0")
                    .map_err(CoreError::Library)?,
                *self
                    ._library
                    .get::<ProcessPitch>(b"pitchee_realtime_f0_process\0")
                    .map_err(CoreError::Library)?,
                *self
                    ._library
                    .get::<ProcessSpectrum>(b"pitchee_spectrum_process\0")
                    .map_err(CoreError::Library)?,
            )
        };
        let options = Options {
            size: std::mem::size_of::<Options>() as u32,
            version: 1,
            context: 2560,
            hop: 256,
            rate: output_rate,
            start: 0.,
        };
        let spectrum_options = SpectrumOptions {
            fft: 4096,
            hop: 256,
            min: 40,
            max: 8000,
            value: 2,
            smoothing: 0.35,
        };
        let mut pitch = ptr::null_mut();
        let mut spectrum = ptr::null_mut();
        let mut error = [0; 4096];
        // SAFETY: outputs and bounded diagnostics are writable, options live through the synchronous call
        let status = unsafe {
            create_pitch(
                self.handle.as_ptr(),
                &options,
                &mut pitch,
                error.as_mut_ptr(),
                error.len(),
            )
        };
        if status != 0 || pitch.is_null() {
            if !pitch.is_null() {
                unsafe { destroy_pitch(pitch) };
            }
            return Err(if status != 0 {
                status_error("realtime initialization", status, &error)
            } else {
                CoreError::UnexpectedNull("realtime initialization")
            });
        }
        // SAFETY: the spectrum owns its output; all options and diagnostics are valid for this call
        let status = unsafe {
            create_spectrum(
                &spectrum_options,
                &mut spectrum,
                error.as_mut_ptr(),
                error.len(),
            )
        };
        if status != 0 || spectrum.is_null() {
            // SAFETY: both non-null handles belong to this creation attempt and the library is live
            unsafe {
                destroy_pitch(pitch);
                if !spectrum.is_null() {
                    destroy_spectrum(spectrum);
                }
            }
            return Err(if status != 0 {
                status_error("spectrum initialization", status, &error)
            } else {
                CoreError::UnexpectedNull("spectrum initialization")
            });
        }
        Ok(NativeLive {
            pitch: NonNull::new(pitch).unwrap(),
            spectrum: NonNull::new(spectrum).unwrap(),
            process_pitch,
            process_spectrum,
            destroy_pitch,
            destroy_spectrum,
            _owner: PhantomData,
        })
    }
}

#[derive(Default)]
struct Output {
    values: LiveOutput,
    error: Option<&'static str>,
}

impl NativeLive<'_> {
    pub fn process(&mut self, pcm: Pcm<'_>) -> Result<LiveOutput, CoreError> {
        if pcm.sample_rate() != 16000 || pcm.channels() != 1 {
            return Err(CoreError::Live("realtime PCM must be mono 16 kHz"));
        }
        let mut output = Output::default();
        let mut error = [0; 4096];
        // SAFETY: Core invokes callbacks synchronously and never retains PCM or the exclusive stack state
        let status = unsafe {
            (self.process_pitch)(
                self.pitch.as_ptr(),
                pcm.samples().as_ptr(),
                pcm.samples().len(),
                Some(pitch),
                (&mut output as *mut Output).cast(),
                error.as_mut_ptr(),
                error.len(),
            )
        };
        if status != 0 {
            return Err(status_error("realtime pitch", status, &error));
        }
        if let Some(error) = output.error {
            return Err(CoreError::Live(error));
        }
        // SAFETY: identical synchronous ownership contract, spectrum samples are mono 16 kHz
        let status = unsafe {
            (self.process_spectrum)(
                self.spectrum.as_ptr(),
                pcm.samples().as_ptr(),
                pcm.samples().len(),
                Some(spectrum),
                (&mut output as *mut Output).cast(),
                error.as_mut_ptr(),
                error.len(),
            )
        };
        if status != 0 {
            return Err(status_error("spectrum", status, &error));
        }
        if let Some(error) = output.error {
            return Err(CoreError::Live(error));
        }
        Ok(output.values)
    }
}
impl Drop for NativeLive<'_> {
    fn drop(&mut self) {
        // SAFETY: handles are uniquely owned and the exclusive analyzer borrow keeps its library alive
        unsafe {
            (self.destroy_pitch)(self.pitch.as_ptr());
            (self.destroy_spectrum)(self.spectrum.as_ptr());
        }
    }
}

unsafe extern "C" fn pitch(record: *const RawPitch, data: *mut c_void) {
    if data.is_null() {
        return;
    }
    // SAFETY: process supplies this exclusively borrowed stack state and a callback-lifetime native record
    let output = unsafe { &mut *data.cast::<Output>() };
    if output.error.is_some() {
        return;
    }
    let Some(record) = (unsafe { record.as_ref() }) else {
        output.error = Some("null realtime frame");
        return;
    };
    if !record.seconds.is_finite()
        || record.seconds < 0.
        || !record.hz.is_finite()
        || !record.confidence.is_finite()
        || !(0. ..=1.).contains(&record.confidence)
        || !matches!(record.voiced, 0 | 1)
        || (record.voiced == 1 && record.hz <= 0.)
        || output
            .values
            .pitch
            .last()
            .is_some_and(|last| last.seconds > record.seconds)
    {
        output.error = Some("invalid realtime frame");
        return;
    }
    if output.values.pitch.len() >= 65536 || output.values.pitch.try_reserve(1).is_err() {
        output.error = Some("realtime frame capacity exceeded");
        return;
    }
    output.values.pitch.push(LivePitch {
        seconds: record.seconds,
        hz: (record.voiced == 1).then_some(record.hz),
        confidence: record.confidence,
    });
}

unsafe extern "C" fn spectrum(record: *const RawSpectrum, data: *mut c_void) {
    if data.is_null() {
        return;
    }
    // SAFETY: process supplies this exclusively borrowed stack state and a callback-lifetime native record
    let output = unsafe { &mut *data.cast::<Output>() };
    if output.error.is_some() {
        return;
    }
    let Some(record) = (unsafe { record.as_ref() }) else {
        output.error = Some("null spectrum frame");
        return;
    };
    if record.count == 0
        || record.count > 2049
        || record
            .first
            .checked_add(record.count)
            .is_none_or(|end| end > 2049)
        || record.magnitudes.is_null()
        || !record.seconds.is_finite()
        || record.seconds < 0.
        || !record.bin_hz.is_finite()
        || record.bin_hz <= 0.
        || ![record.peak, record.centroid, record.rolloff]
            .iter()
            .all(|value| value.is_finite() && (0. ..=8000.).contains(value))
        || !record.flatness.is_finite()
        || !(0. ..=1.).contains(&record.flatness)
    {
        output.error = Some("invalid spectrum frame");
        return;
    }
    // SAFETY: the trusted Core contract supplies count readable floats, bounded by the fixed FFT shape
    let values = unsafe { std::slice::from_raw_parts(record.magnitudes, record.count) };
    if !values.iter().all(|value| value.is_finite()) {
        output.error = Some("nonfinite spectrum magnitude");
        return;
    }
    let mut magnitudes = Vec::new();
    if magnitudes.try_reserve_exact(record.count).is_err() {
        output.error = Some("cannot allocate spectrum bins");
        return;
    }
    magnitudes.extend_from_slice(values);
    output.values.spectrum = Some(SpectrumFrame {
        seconds: record.seconds,
        magnitudes,
        first_bin: record.first,
        bin_hz: record.bin_hz,
        peak_hz: record.peak,
        centroid_hz: record.centroid,
        rolloff_hz: record.rolloff,
        flatness: record.flatness,
    });
}
