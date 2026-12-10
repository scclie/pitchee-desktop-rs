//! source InsightsDashboard rules, presentation statistics do not recalculate native scores
use crate::calendar::LocalDate;
use crate::{
    calendar::{local_date, range_start},
    history::HistoryEntry,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

pub struct Activity {
    pub opened: BTreeSet<LocalDate>,
    pub recorded: BTreeSet<LocalDate>,
    pub earliest_month: LocalDate,
    records: BTreeMap<LocalDate, Vec<usize>>,
}

impl Activity {
    pub fn build(
        entries: &[HistoryEntry],
        opened: &[LocalDate],
        today: LocalDate,
    ) -> io::Result<Self> {
        let opened: BTreeSet<_> = opened.iter().copied().collect();
        let mut records = BTreeMap::<LocalDate, Vec<usize>>::new();
        for (index, entry) in entries.iter().enumerate() {
            records
                .entry(local_date(entry.timestamp_ms)?)
                .or_default()
                .push(index);
        }
        for indices in records.values_mut() {
            indices.sort_by(|a, b| entries[*b].timestamp_ms.cmp(&entries[*a].timestamp_ms));
        }
        let recorded: BTreeSet<_> = records.keys().copied().collect();
        let earliest_month = opened
            .iter()
            .chain(recorded.iter())
            .copied()
            .min()
            .unwrap_or(today)
            .month_start();
        Ok(Self {
            opened,
            recorded,
            earliest_month,
            records,
        })
    }
    pub fn selected(&self, day: LocalDate) -> &[usize] {
        self.records.get(&day).map_or(&[], Vec::as_slice)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Range {
    #[default]
    Seven,
    Thirty,
    Ninety,
    All,
}
impl Range {
    pub const ALL: [Self; 4] = [Self::Seven, Self::Thirty, Self::Ninety, Self::All];
    pub fn label(self) -> &'static str {
        match self {
            Self::Seven => "7 days",
            Self::Thirty => "30 days",
            Self::Ninety => "90 days",
            Self::All => "All",
        }
    }
    fn days(self) -> Option<u32> {
        match self {
            Self::Seven => Some(7),
            Self::Thirty => Some(30),
            Self::Ninety => Some(90),
            Self::All => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Metric {
    Overall,
    Naturalness,
    Timbre,
    Pitch,
    Variation,
}
impl Metric {
    pub fn title(self) -> &'static str {
        match self {
            Self::Overall => "Overall score",
            Self::Naturalness => "Naturalness",
            Self::Timbre => "Timbre score",
            Self::Pitch => "Pitch",
            Self::Variation => "Pitch Variation",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Overall => {
                "The overall score combines timbre, naturalness, pitch, and the active scoring rules."
            }
            Self::Naturalness => {
                "Naturalness reflects how relaxed, connected, and conversational the voice sounds."
            }
            Self::Timbre => {
                "The timbre score reflects the model’s judgment of brightness and softness."
            }
            Self::Pitch => {
                "Mean pitch is the average pitch across the recording and shows where your voice sits."
            }
            Self::Variation => {
                "Pitch variation is the standard deviation of pitch across the recording, showing pitch stability."
            }
        }
    }
    pub fn value(self, entry: &HistoryEntry) -> Option<f64> {
        match self {
            Self::Overall => Some(entry.score),
            Self::Naturalness => Some(entry.naturalness),
            Self::Timbre => Some(entry.timbre),
            Self::Pitch => entry.mean_hz,
            Self::Variation => entry.variation_hz,
        }
    }
    pub fn format(self, value: Option<f64>) -> String {
        value.filter(|v| v.is_finite()).map_or_else(
            || "--".into(),
            |v| {
                if matches!(self, Self::Pitch | Self::Variation) {
                    format!("{v:.1}")
                } else {
                    format!("{v:.0}")
                }
            },
        )
    }
}

pub struct Selection {
    pub visible: Vec<usize>,
    pub daily: Vec<usize>,
    pub pitch_average: Option<f64>,
}
impl Selection {
    pub fn build_with_live(
        entries: &[HistoryEntry],
        live: &[crate::live_history::LiveEntry],
        range: Range,
        now: u64,
    ) -> io::Result<Self> {
        let mut selection = Self::build(entries, range, now)?;
        let start = range
            .days()
            .map(|days| range_start(now, days))
            .transpose()?;
        selection.pitch_average = average(
            selection
                .visible
                .iter()
                .filter(|index| entries[**index].timestamp_ms > 0)
                .filter_map(|index| entries[*index].mean_hz)
                .chain(
                    live.iter()
                        .filter(|entry| {
                            entry.timestamp_ms > 0
                                && entry.timestamp_ms <= now
                                && start.is_none_or(|start| entry.timestamp_ms as i128 >= start)
                        })
                        .filter_map(|entry| entry.mean_hz),
                )
                .filter(|hz| hz.is_finite() && *hz > 0.),
        );
        Ok(selection)
    }
    pub fn build(entries: &[HistoryEntry], range: Range, now: u64) -> io::Result<Self> {
        let start = range
            .days()
            .map(|days| range_start(now, days))
            .transpose()?;
        select(entries, now, start, local_date)
    }
    pub fn baseline(&self, entries: &[HistoryEntry], metric: Metric) -> Option<f64> {
        if metric == Metric::Pitch {
            return self.pitch_average;
        }
        average(
            self.daily
                .iter()
                .take(self.daily.len().saturating_sub(1))
                .filter_map(|index| metric.value(&entries[*index])),
        )
    }
    pub fn samples(&self, entries: &[HistoryEntry], metric: Metric) -> Vec<(usize, f64)> {
        self.daily
            .iter()
            .filter_map(|index| metric.value(&entries[*index]).map(|value| (*index, value)))
            .collect()
    }
}

fn select<K: Ord>(
    entries: &[HistoryEntry],
    now: u64,
    start: Option<i128>,
    mut day: impl FnMut(u64) -> io::Result<K>,
) -> io::Result<Selection> {
    let visible: Vec<_> = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            entry.timestamp_ms <= now
                && start.is_none_or(|start| entry.timestamp_ms as i128 >= start)
        })
        .map(|(index, _)| index)
        .collect();
    let mut days = BTreeMap::<K, usize>::new();
    for index in &visible {
        let entry = &entries[*index];
        let key = day(entry.timestamp_ms)?;
        if let Some(previous) = days.get_mut(&key) {
            let old = &entries[*previous];
            if entry.score > old.score
                || (entry.score == old.score && entry.timestamp_ms > old.timestamp_ms)
            {
                *previous = *index;
            }
        } else {
            days.insert(key, *index);
        }
    }
    let mut daily: Vec<_> = days.into_values().collect();
    daily.sort_by_key(|index| entries[*index].timestamp_ms);
    let pitch_average = average(
        visible
            .iter()
            .filter(|index| entries[**index].timestamp_ms > 0)
            .filter_map(|index| entries[*index].mean_hz),
    );
    Ok(Selection {
        visible,
        daily,
        pitch_average,
    })
}

pub fn average(values: impl IntoIterator<Item = f64>) -> Option<f64> {
    let values: Vec<_> = values.into_iter().collect();
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}
pub fn change(current: f64, baseline: f64) -> Option<f64> {
    if !current.is_finite() || !baseline.is_finite() || baseline == 0. {
        return None;
    }
    let result = (current - baseline) / baseline.abs() * 100.;
    (result.is_finite() && result.abs() >= 0.5).then_some(result)
}
pub fn chart_range(values: &[f64]) -> (f64, f64) {
    if values.is_empty() {
        return (0., 1.);
    }
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let padding = ((max - min) * 0.2).max(1.);
    ((min - padding).max(0.), max + padding)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(timestamp: u64, score: f64, pitch: Option<f64>) -> HistoryEntry {
        HistoryEntry {
            pinned: false,
            id: timestamp.to_string(),
            timestamp_ms: timestamp,
            duration_seconds: 6.,
            score,
            timbre: score,
            naturalness: score,
            mean_hz: pitch,
            variation_hz: None,
            profile: "feminization".into(),
        }
    }
    #[test]
    fn daily_best_uses_score_then_newer_timestamp_and_not_the_latest_record() {
        let entries = [
            entry(10, 90., Some(100.)),
            entry(20, 10., Some(200.)),
            entry(30, 90., None),
            entry(110, 50., Some(300.)),
            entry(999, 100., Some(500.)),
        ];
        let selection = select(&entries, 200, None, |time| Ok(time / 100)).unwrap();
        assert_eq!(selection.visible, vec![0, 1, 2, 3]);
        assert_eq!(selection.daily, vec![2, 3]);
        assert_eq!(selection.baseline(&entries, Metric::Overall), Some(90.));
        assert_eq!(selection.pitch_average, Some(200.));
        assert_eq!(selection.samples(&entries, Metric::Pitch), vec![(3, 300.)]);
    }
    #[test]
    fn range_start_is_inclusive_and_future_records_are_excluded_even_for_all() {
        let entries = [
            entry(0, 0., Some(10.)),
            entry(100, 50., Some(100.)),
            entry(200, 80., Some(200.)),
            entry(201, 90., Some(300.)),
        ];
        assert_eq!(
            select(&entries, 200, Some(100), Ok).unwrap().visible,
            vec![1, 2]
        );
        assert_eq!(
            select(&entries, 200, None, Ok).unwrap().pitch_average,
            Some(150.)
        );
    }
    #[test]
    fn changes_and_pitch_padding_keep_source_boundaries() {
        assert_eq!(change(1., 0.), None);
        assert_eq!(change(100.49, 100.), None);
        assert_eq!(change(100.5, 100.), Some(0.5));
        assert_eq!(chart_range(&[]), (0., 1.));
        assert_eq!(chart_range(&[100.]), (99., 101.));
        assert_eq!(chart_range(&[100., 200.]), (80., 220.));
    }

    #[test]
    fn overview_pitch_stays_unavailable_if_the_latest_daily_best_has_no_pitch() {
        let entries = [
            entry(10, 60., Some(100.)),
            entry(110, 50., Some(200.)),
            entry(120, 80., None),
        ];
        let selection = select(&entries, 200, None, |time| Ok(time / 100)).unwrap();
        assert_eq!(selection.visible.len(), 3);
        assert_eq!(selection.daily, vec![0, 2]);
        assert_eq!(
            Metric::Pitch.value(&entries[*selection.daily.last().unwrap()]),
            None
        );
        assert_eq!(selection.samples(&entries, Metric::Pitch), vec![(0, 100.)]);
        assert_eq!(selection.baseline(&entries, Metric::Pitch), Some(150.));
    }
}
