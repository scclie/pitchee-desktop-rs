use crate::core::{AnalyzerOptions, OptionsError, android_threads_for_processors};
use serde_json::{Map, Value};
use std::io;

const THREADS: &str = "core_threads";
const MIN_F0: &str = "core_min_f0_hz";
const MAX_F0: &str = "core_max_f0_hz";
const CONFIDENCE: &str = "core_min_confidence";
const STYLE: &str = "pitch_chart_style";
const GAP: &str = "pitch_gap_ms_v2";
const RATE: &str = "pitch_f0_sample_rate";
const LEGACY_RATE: &str = "pitch_update_fps";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PitchChartStyle {
    #[default]
    Curve,
    Dots,
}

impl PitchChartStyle {
    pub fn from_raw(raw: Option<&str>) -> Self {
        match raw {
            Some("DOTS") => Self::Dots,
            _ => Self::Curve,
        }
    }

    pub fn raw_value(self) -> &'static str {
        match self {
            Self::Curve => "CURVE",
            Self::Dots => "DOTS",
        }
    }
}

/// effective source getters retain independent frequency limits until native conversion
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoreSettings {
    threads: i32,
    min_f0_hz: f32,
    max_f0_hz: f32,
    min_confidence: f32,
}

// private finite fields make equality reflexive for every constructible setting
impl Eq for CoreSettings {}

impl CoreSettings {
    pub fn threads(self) -> i32 {
        self.threads
    }

    pub fn min_f0_hz(self) -> f32 {
        self.min_f0_hz
    }

    pub fn max_f0_hz(self) -> f32 {
        self.max_f0_hz
    }

    pub fn min_confidence(self) -> f32 {
        self.min_confidence
    }

    /// validates creation options without loading a library or starting analysis
    pub fn analyzer_options(self) -> Result<AnalyzerOptions, OptionsError> {
        AnalyzerOptions::new(
            self.threads,
            self.min_f0_hz,
            self.max_f0_hz.max(self.min_f0_hz + 20.0),
            self.min_confidence,
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PitchDisplaySettings {
    chart_style: PitchChartStyle,
    gap_ms: i64,
    f0_rate: i64,
}

impl PitchDisplaySettings {
    pub fn chart_style(self) -> PitchChartStyle {
        self.chart_style
    }

    pub fn gap_ms(self) -> i64 {
        self.gap_ms
    }

    pub fn f0_rate(self) -> i64 {
        self.f0_rate
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AdvancedSettings {
    pub core: CoreSettings,
    pub pitch: PitchDisplaySettings,
}

impl Default for AdvancedSettings {
    fn default() -> Self {
        Self::defaults_for_processors(host_processors())
    }
}

impl AdvancedSettings {
    pub fn defaults_for_processors(processors: usize) -> Self {
        Self {
            core: CoreSettings {
                threads: android_threads_for_processors(processors),
                min_f0_hz: 75.0,
                max_f0_hz: 350.0,
                min_confidence: 0.9,
            },
            pitch: PitchDisplaySettings {
                chart_style: PitchChartStyle::Curve,
                gap_ms: 200,
                f0_rate: 30,
            },
        }
    }

    /// reads effective values without migrating aliases or mutating the document
    pub fn from_document(value: &Value, processors: usize) -> io::Result<Self> {
        let object = value
            .as_object()
            .ok_or_else(|| io::Error::other("advanced preferences must be a json object"))?;
        let defaults = Self::defaults_for_processors(processors);
        let style = match object.get(STYLE) {
            None => None,
            Some(value) => Some(value.as_str().ok_or_else(|| invalid(STYLE))?),
        };
        // the current key takes precedence even when a stale alias has an invalid type
        let rate_key = if object.contains_key(RATE) {
            RATE
        } else {
            LEGACY_RATE
        };
        Ok(Self {
            core: CoreSettings {
                threads: integer(
                    object,
                    THREADS,
                    i64::from(defaults.core.threads),
                    1,
                    max_threads(processors),
                )? as i32,
                min_f0_hz: float(object, MIN_F0, 75.0)?.clamp(50.0, 980.0),
                max_f0_hz: float(object, MAX_F0, 350.0)?.clamp(70.0, 1000.0),
                min_confidence: float(object, CONFIDENCE, 0.9)?.clamp(0.3, 0.99),
            },
            pitch: PitchDisplaySettings {
                chart_style: PitchChartStyle::from_raw(style),
                gap_ms: integer(object, GAP, 200, 50, 1000)?,
                f0_rate: integer(object, rate_key, 30, 20, 60)?,
            },
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AdvancedUpdate {
    MinF0(f32),
    MaxF0(f32),
    Confidence(f32),
    Threads(i64),
    ChartStyle(PitchChartStyle),
    GapMs(i64),
    F0Rate(i64),
    Reset,
}

impl AdvancedUpdate {
    pub(crate) fn normalized(self, processors: usize) -> io::Result<Self> {
        Ok(match self {
            Self::MinF0(value) => Self::MinF0(finite(value, MIN_F0)?.clamp(50.0, 1000.0)),
            Self::MaxF0(value) => Self::MaxF0(finite(value, MAX_F0)?.clamp(50.0, 1000.0)),
            Self::Confidence(value) => {
                Self::Confidence(finite(value, CONFIDENCE)?.clamp(0.3, 0.99))
            }
            Self::Threads(value) => Self::Threads(value.clamp(1, max_threads(processors))),
            Self::GapMs(value) => Self::GapMs(value.clamp(50, 1000)),
            Self::F0Rate(value) => Self::F0Rate(value.clamp(20, 60)),
            update => update,
        })
    }

    pub(crate) fn apply(self, document: &mut Value) {
        match self {
            Self::MinF0(value) => document[MIN_F0] = value.into(),
            Self::MaxF0(value) => document[MAX_F0] = value.into(),
            Self::Confidence(value) => document[CONFIDENCE] = value.into(),
            Self::Threads(value) => document[THREADS] = value.into(),
            Self::ChartStyle(value) => document[STYLE] = value.raw_value().into(),
            Self::GapMs(value) => document[GAP] = value.into(),
            Self::F0Rate(value) => {
                document[RATE] = value.into();
                document.as_object_mut().unwrap().remove(LEGACY_RATE);
            }
            Self::Reset => {
                // reset is scoped to recognized fields in the shared desktop namespace
                let object = document.as_object_mut().unwrap();
                for key in [THREADS, MIN_F0, MAX_F0, CONFIDENCE, GAP, RATE, LEGACY_RATE] {
                    object.remove(key);
                }
            }
        }
    }
}

/// position increases sensitivity by shortening the gap, ties round toward positive infinity
pub fn gap_threshold_ms(position: f32) -> io::Result<i64> {
    let position = finite(position, "gap sensitivity")?.clamp(0.0, 1.0);
    Ok((1000.0 - position * 950.0).round() as i64)
}

pub fn gap_sensitivity(gap_ms: i64) -> f32 {
    (1000 - gap_ms.clamp(50, 1000)) as f32 / 950.0
}

pub(crate) fn host_processors() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from)
}

fn max_threads(processors: usize) -> i64 {
    processors.clamp(1, 8) as i64
}

fn invalid(key: &str) -> io::Error {
    io::Error::other(format!("invalid advanced preference: {key}"))
}

fn finite(value: f32, key: &str) -> io::Result<f32> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(invalid(key))
    }
}

fn float(object: &Map<String, Value>, key: &str, default: f32) -> io::Result<f32> {
    match object.get(key) {
        None => Ok(default),
        Some(value) => finite(value.as_f64().ok_or_else(|| invalid(key))? as f32, key),
    }
}

fn integer(
    object: &Map<String, Value>,
    key: &str,
    default: i64,
    min: i64,
    max: i64,
) -> io::Result<i64> {
    match object.get(key) {
        None => Ok(default),
        Some(value) => {
            let value = match (value.as_i64(), value.as_u64()) {
                (Some(value), _) => i128::from(value),
                (_, Some(value)) => i128::from(value),
                _ => return Err(invalid(key)),
            };
            Ok(value.clamp(i128::from(min), i128::from(max)) as i64)
        }
    }
}
