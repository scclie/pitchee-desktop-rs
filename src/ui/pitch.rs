//! recorded pitch in (seconds, Hz); no GPUI or pixel coordinates here.
use crate::result::PitchWindow;

/// returns one midpoint per voiced window; nulls and time gaps break the line.
/// windows must be ordered and non-overlapping, as checked by `AnalysisResult::parse`.
/// keeps single-point segments so the renderer can draw them as dots.
pub fn segments(windows: &[PitchWindow]) -> Vec<Vec<(f64, f64)>> {
    let mut segments = Vec::new();
    let mut current = Vec::new();
    let mut previous_end = None;
    for window in windows {
        if previous_end.is_some_and(|end| window.start_seconds > end) && !current.is_empty() {
            segments.push(std::mem::take(&mut current));
        }
        match window.f0_hz {
            Some(hz) => current.push((
                window.start_seconds + (window.end_seconds - window.start_seconds) / 2.0,
                hz,
            )),
            None if !current.is_empty() => segments.push(std::mem::take(&mut current)),
            None => {}
        }
        previous_end = Some(window.end_seconds);
    }
    if !current.is_empty() {
        segments.push(current);
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::result::PitchWindow;

    fn window(start: f64, end: f64, f0: Option<f64>) -> PitchWindow {
        PitchWindow {
            start_seconds: start,
            end_seconds: end,
            f0_hz: f0,
        }
    }

    #[test]
    fn empty_clip_has_no_segments() {
        assert!(segments(&[]).is_empty());
    }

    #[test]
    fn single_window_is_a_midpoint_in_seconds_and_hz() {
        assert_eq!(
            segments(&[window(1.0, 2.0, Some(220.0))]),
            vec![vec![(1.5, 220.0)]]
        );
    }

    #[test]
    fn all_unvoiced_has_no_segments() {
        assert!(segments(&[window(0.0, 1.0, None), window(1.0, 2.0, None)]).is_empty());
    }

    #[test]
    fn null_window_breaks_voiced_polylines() {
        assert_eq!(
            segments(&[
                window(0.0, 1.0, Some(200.0)),
                window(1.0, 2.0, Some(210.0)),
                window(2.0, 3.0, None),
                window(3.0, 4.0, Some(220.0)),
            ]),
            vec![vec![(0.5, 200.0), (1.5, 210.0)], vec![(3.5, 220.0)]]
        );
    }

    #[test]
    fn missing_time_interval_also_breaks_a_polyline() {
        assert_eq!(
            segments(&[window(0.0, 1.0, Some(200.0)), window(2.0, 3.0, Some(220.0))]),
            vec![vec![(0.5, 200.0)], vec![(2.5, 220.0)]]
        );
    }
}
