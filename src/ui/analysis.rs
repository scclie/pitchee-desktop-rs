use crate::{
    assets::Icon,
    core::{ProgressStage, ScoreProfile},
    design::{
        palette::Palette,
        theme::{ThemeRole, ThemeScheme},
    },
    navigation::appearance_mode,
    passages::PassageSettings,
    preferences::VoicePreference,
    session::{Session, SessionState},
};
use gpui::{
    Context, FocusHandle, FontWeight, KeyDownEvent, PathBuilder, Render, Task, Window, canvas, div,
    point, prelude::*, px, rgba, svg,
};
use std::{path::PathBuf, time::Duration};

pub(super) struct Analysis {
    pub(super) tools_panel: bool,
    pub(super) previous: Option<crate::history::HistoryEntry>,
    pub(super) compare_previous: bool,
    pub(super) comparison_focus: FocusHandle,
    pub(super) comparison_loaded: bool,
    pub(super) comparison_task: Option<Task<()>>,
    pub(super) comparison_error: Option<String>,
    pub(super) chart_time: Option<f64>,
    pub(super) chart_drag: Option<usize>,
    pub(super) chart_bounds: [gpui::Bounds<gpui::Pixels>; 3],
    pub(super) chart_focus: [FocusHandle; 3],
    pub(super) capture_visual: super::recording_stage::CaptureVisual,
    pub(super) save_focus: FocusHandle,
    pub(super) save_error: Option<String>,
    pub(super) passage_pager: super::reading_passage::Pager,
    pub(super) passage_focus: FocusHandle,
    pub(super) history: Option<Result<crate::history::HistoryStore, String>>,
    pub(super) read_only: bool,
    pub(super) audio_warning: Option<String>,
    activation: Option<gpui::Subscription>,
    pub(super) player: Option<crate::playback::Playback>,
    pub(super) player_poll: Option<Task<()>>,
    pub(super) player_expanded: bool,
    pub(super) player_focus: [FocusHandle; 3],
    pub(super) seek_bounds: gpui::Bounds<gpui::Pixels>,
    pub(super) seeking: Option<bool>,
    pub(super) detail: Option<super::result_details::DetailPage>,
    pub(super) detail_focus: [FocusHandle; 12],
    pub(super) detail_scroll: gpui::ScrollHandle,
    pub(super) session: Option<Session>,
    pub(super) state: Option<SessionState>,
    poll: Option<Task<()>>,
    focus: FocusHandle,
    pub palette: Palette,
    pub goal: VoicePreference,
    pub advanced: crate::advanced::AdvancedSettings,
    pub passages: PassageSettings,
}

impl Analysis {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            tools_panel: false,
            previous: None,
            compare_previous: false,
            comparison_focus: cx.focus_handle(),
            comparison_loaded: false,
            comparison_task: None,
            comparison_error: None,
            chart_time: None,
            chart_drag: None,
            chart_bounds: Default::default(),
            chart_focus: std::array::from_fn(|_| cx.focus_handle()),
            capture_visual: Default::default(),
            save_focus: cx.focus_handle(),
            save_error: None,
            passage_pager: Default::default(),
            passage_focus: cx.focus_handle(),
            history: None,
            read_only: false,
            audio_warning: None,
            activation: None,
            player: None,
            player_poll: None,
            player_expanded: false,
            player_focus: std::array::from_fn(|_| cx.focus_handle()),
            seek_bounds: Default::default(),
            seeking: None,
            detail: None,
            detail_focus: std::array::from_fn(|_| cx.focus_handle()),
            detail_scroll: gpui::ScrollHandle::new(),
            session: None,
            state: None,
            poll: None,
            focus: cx.focus_handle().tab_index(0),
            palette: Palette::default(),
            goal: VoicePreference::Feminine,
            advanced: Default::default(),
            passages: Default::default(),
        }
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        self.stop_playback();
        if let Some(session) = &self.session {
            session.cancel();
        }
        cx.notify();
    }

    fn action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.session.as_ref().is_some_and(Session::is_saving) {
            return;
        }
        if let Some(session) = &self.session
            && !session.state().is_finished()
        {
            if matches!(self.state, Some(SessionState::Recording { .. })) {
                session.stop();
            }
            return;
        }
        let options = match self.advanced.core.analyzer_options() {
            Ok(options) => options,
            Err(error) => {
                self.state = Some(SessionState::Error(error.to_string()));
                cx.notify();
                return;
            }
        };
        self.detail = None;
        let Some(models) = std::env::var_os("PITCHEE_MODELS_DIR").filter(|p| !p.is_empty()) else {
            self.state = Some(SessionState::Error("PITCHEE_MODELS_DIR is not set".into()));
            cx.notify();
            return;
        };
        self.stop_playback();
        match Session::start_with_history(
            PathBuf::from(models),
            options,
            ScoreProfile::from(self.goal),
            self.history
                .as_ref()
                .and_then(|store| store.as_ref().ok())
                .cloned(),
        ) {
            Ok(session) => {
                self.previous = None;
                self.compare_previous = false;
                self.comparison_loaded = false;
                self.comparison_task = None;
                self.comparison_error = None;
                self.chart_time = None;
                self.chart_drag = None;
                self.capture_visual = Default::default();
                self.save_error = None;
                self.player = None;
                self.player_expanded = false;
                self.session = Some(session);
                self.state = Some(SessionState::Starting);
                self.watch_session(window, cx);
            }
            Err(error) => self.state = Some(SessionState::Error(error.to_string())),
        }
        cx.notify();
    }

    pub(super) fn watch_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.poll = Some(cx.spawn_in(window, async move |view, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let done = view
                    .update_in(cx, |view, window, cx| {
                        let Some(session) = &view.session else {
                            return true;
                        };
                        let state = session.state();
                        if matches!(state, SessionState::Recording { .. }) {
                            view.capture_visual.push_peak(session.take_peak());
                        }
                        let done = state.is_finished() && !session.is_saving();
                        if done && matches!(session.save_status(), Some(Ok(_))) {
                            cx.emit(HistoryChanged);
                            if view.save_focus.is_focused(window) && window.is_window_active() {
                                view.focus.focus(window);
                            }
                        }
                        if done && view.player.is_none() {
                            view.player = session
                                .audio()
                                .and_then(|audio| crate::playback::Playback::new(audio).ok());
                        }
                        view.state = Some(state);
                        if done {
                            view.load_comparison(window, cx);
                        }
                        cx.notify();
                        done
                    })
                    .unwrap_or(true);
                if done {
                    break;
                }
            }
        }));
    }

    pub(super) fn retry_analysis(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self
            .session
            .as_ref()
            .filter(|s| s.state().is_finished() && !s.is_saving())
        else {
            return;
        };
        let Some(audio) = session.audio() else {
            return;
        };
        let Some(models) = std::env::var_os("PITCHEE_MODELS_DIR").filter(|p| !p.is_empty()) else {
            self.state = Some(SessionState::Error("PITCHEE_MODELS_DIR is not set".into()));
            cx.notify();
            return;
        };
        let options = match self.advanced.core.analyzer_options() {
            Ok(options) => options,
            Err(error) => {
                self.state = Some(SessionState::Error(error.to_string()));
                cx.notify();
                return;
            }
        };
        self.stop_playback();
        match Session::retry_with_history(
            models.into(),
            options,
            self.goal.into(),
            audio,
            self.history
                .as_ref()
                .and_then(|store| store.as_ref().ok())
                .cloned(),
        ) {
            Ok(session) => {
                self.previous = None;
                self.compare_previous = false;
                self.comparison_loaded = false;
                self.comparison_task = None;
                self.comparison_error = None;
                self.chart_time = None;
                self.chart_drag = None;
                self.save_error = None;
                self.session = Some(session);
                self.state = Some(SessionState::Starting);
                self.detail = None;
                self.watch_session(window, cx);
            }
            Err(error) => self.state = Some(SessionState::Error(error.to_string())),
        }
        cx.notify();
    }
}

pub(super) struct HistoryChanged;
impl gpui::EventEmitter<HistoryChanged> for Analysis {}

fn progress_label(stage: ProgressStage) -> &'static str {
    use ProgressStage::*;
    match stage {
        LoadingAudio => "Reading audio",
        ResamplingAudio => "Normalizing sample rate",
        AnalyzingF0 => "Analyzing pitch",
        DetectingSpeech => "Detecting speech",
        PreparingVfpWindows => "Preparing timbre windows",
        ExtractingVfpEmbeddings => "Extracting timbre features",
        ClassifyingVfpWindows => "Scoring timbre",
        PreparingNaturalnessWindows => "Preparing naturalness windows",
        ExtractingNaturalnessEmbeddings => "Extracting naturalness features",
        ScoringNaturalnessWindows => "Scoring naturalness",
        CalculatingScores => "Calculating overall score",
        SerializingResult => "Preparing report",
        Completed => "Analysis complete",
        PreparingVoiceHealth
        | ExtractingVoiceHealthEmbeddings
        | ScoringVoiceHealth
        | Unknown(_) => "Analyzing voice",
    }
}

impl Render for Analysis {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.activation.is_none() {
            self.activation = Some(cx.observe_window_activation(window, |view, window, cx| {
                if !window.is_window_active()
                    && (view.seeking.is_some() || view.chart_drag.is_some())
                {
                    view.stop_playback();
                    cx.notify();
                }
            }));
        }
        let scheme = ThemeScheme::new(self.palette, appearance_mode(window.appearance()));
        if self.tools_panel {
            return div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(18.))
                .when(self.player.is_some(), |view| {
                    view.child(self.player_content(&scheme, window, cx))
                })
                .child(self.reading_passage(&scheme, window, cx))
                .into_any_element();
        }
        let color = |role| rgba(scheme.color(role).to_rgba());
        if self.detail.is_some() {
            return self.detail_view(&scheme, window, cx).into_any_element();
        }
        let mut content = div()
            .id("analysis-screen")
            .size_full()
            .overflow_y_scroll()
            .px(px(20.))
            .py(px(24.))
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(
                div()
                    .text_size(px(28.))
                    .line_height(px(36.))
                    .font_weight(FontWeight::BOLD)
                    .child("Analyze your voice"),
            );
        if let Some(SessionState::Complete(result)) = &self.state {
            content = content.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.))
                    .child(score_chart(
                        result,
                        self.previous
                            .as_ref()
                            .filter(|_| self.compare_previous)
                            .map_or(result.composite, |entry| entry.score),
                        window,
                    ))
                    .when(self.player.is_some(), |content| {
                        content.child(self.player_content(&scheme, window, cx))
                    })
                    .child(self.result_content(result, &scheme, window, cx)),
            );
        }
        if let Some(error) = &self.audio_warning {
            content = content.child(
                div()
                    .text_color(color(ThemeRole::OnSurfaceVariant))
                    .child(format!("Audio unavailable: {error}")),
            );
        }
        if self.read_only {
            return content.into_any_element();
        }
        if let Some(SessionState::Complete(_)) = self.state {
            content = content.child(self.history_save_content(&scheme, window, cx));
        }
        let active = matches!(self.state, Some(SessionState::Recording { .. }));
        let busy = self.state.as_ref().is_some_and(|s| !s.is_finished())
            || self.session.as_ref().is_some_and(Session::is_saving);
        let disabled = busy && !active;
        let fraction = match self.state {
            Some(SessionState::Recording { speech, .. }) => (speech / 5.).clamp(0., 1.),
            Some(SessionState::Starting) => 0.04,
            Some(SessionState::Finalizing | SessionState::Analyzing(None)) => 0.11,
            Some(SessionState::Analyzing(Some(event))) => 0.11 + 0.89 * event.fraction,
            Some(SessionState::Saving) => 1.,
            _ => 0.,
        };
        let visual =
            self.capture_visual
                .frame(active, busy, fraction as f32, std::time::Instant::now());
        if visual.moving {
            window.request_animation_frame();
        }
        let (mut title, subtitle) = match &self.state {
            Some(SessionState::Starting) => ("Loading models".into(), String::new()),
            Some(SessionState::Finalizing) => ("Detecting speech".into(), String::new()),
            Some(SessionState::Saving) => ("Saving recording".into(), String::new()),
            Some(SessionState::Analyzing(progress)) => (
                progress
                    .map_or("Analyzing voice", |p| progress_label(p.stage))
                    .into(),
                progress
                    .filter(|p| p.total > 0)
                    .map_or_else(String::new, |p| format!("{} / {}", p.completed, p.total)),
            ),
            Some(SessionState::Recording { elapsed, speech }) => (
                format!("{:02}:{:02}", *elapsed as u64 / 60, *elapsed as u64 % 60),
                format!("{speech:.1} / 5.0 s"),
            ),
            Some(SessionState::Complete(_)) => ("Record again".into(), String::new()),
            _ => ("Tap to start recording".into(), "At least 5 seconds".into()),
        };
        if self.session.as_ref().is_some_and(Session::is_saving) {
            title = "Saving recording".into();
        }
        let mut button = div()
            .id("record-action")
            .track_focus(&self.focus)
            .tab_index(0)
            .size(px(118.))
            .rounded_full()
            .bg(color(if disabled {
                ThemeRole::PrimaryContainer
            } else {
                ThemeRole::Primary
            }))
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|view, event, window, cx| {
                if matches!(event, gpui::ClickEvent::Mouse(_)) {
                    view.focus.focus(window);
                    view.action(window, cx);
                }
            }))
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") && !event.is_held {
                    view.action(window, cx);
                    cx.stop_propagation();
                } else if event.keystroke.key == "tab" {
                    if event.keystroke.modifiers.shift {
                        window.focus_prev();
                    } else {
                        window.focus_next();
                    }
                    cx.stop_propagation();
                }
            }));
        if !disabled {
            button = button.cursor_pointer();
        }
        if self.focus.is_focused(window) {
            button = button.border_2().border_color(color(ThemeRole::OnSurface));
        }
        button = if active {
            button.child(
                div()
                    .size(px(32.))
                    .rounded(px(5.))
                    .bg(color(ThemeRole::OnPrimary)),
            )
        } else {
            button.child(svg().path(Icon::Mic.path()).size(px(44.)).text_color(color(
                if disabled {
                    ThemeRole::OnPrimaryContainer
                } else {
                    ThemeRole::OnPrimary
                },
            )))
        };
        content = content.child(
            div()
                .flex_1()
                .min_h(px(260.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(16.))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(220.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(self.capture_visual.waveform(&scheme, visual.alpha))
                        .when(active, |view| {
                            view.child(
                                div()
                                    .absolute()
                                    .size(px(184. * visual.pulse))
                                    .rounded_full()
                                    .bg(super::source_card::with_alpha(
                                        color(ThemeRole::PrimaryContainer),
                                        0.46,
                                    )),
                            )
                        })
                        .child(
                            div()
                                .relative()
                                .size(px(172.))
                                .rounded_full()
                                .border_4()
                                .border_color(super::source_card::with_alpha(
                                    color(ThemeRole::Primary),
                                    0.16,
                                ))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(progress_arc(
                                    f64::from(visual.progress),
                                    color(ThemeRole::Primary),
                                ))
                                .child(button),
                        ),
                )
                .child(
                    div()
                        .text_size(px(if active { 36. } else { 22. }))
                        .font_weight(FontWeight::BOLD)
                        .child(title),
                )
                .child(
                    div()
                        .text_color(color(ThemeRole::OnSurfaceVariant))
                        .child(subtitle),
                )
                .when(active, |view| view.child("Stop and analyze")),
        );
        if let Some(SessionState::Error(error)) = &self.state {
            content = content.child(
                div()
                    .text_color(color(ThemeRole::Error))
                    .child(error.clone()),
            );
            if self.player.is_some() {
                content = content.child(self.player_content(&scheme, window, cx));
            }
        }
        content
            .child(self.reading_passage(&scheme, window, cx))
            .into_any_element()
    }
}

fn progress_arc(fraction: f64, color: gpui::Rgba) -> impl IntoElement {
    canvas(
        move |bounds, _, _| bounds,
        move |_, bounds, window, _| {
            if fraction <= 0. {
                return;
            }
            let mut path = PathBuilder::stroke(px(5.));
            let radius = f32::from(bounds.size.width) / 2. - 2.5;
            let center = bounds.center();
            let steps = (fraction * 180.).ceil() as usize;
            for index in 0..=steps {
                let angle = -std::f32::consts::FRAC_PI_2
                    + std::f32::consts::TAU * fraction as f32 * index as f32 / steps as f32;
                let position = point(
                    center.x + px(radius * angle.cos()),
                    center.y + px(radius * angle.sin()),
                );
                if index == 0 {
                    path.move_to(position);
                } else {
                    path.line_to(position);
                }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .inset_0()
}

fn score_chart(result: &crate::result::AnalysisResult, score: f64, window: &Window) -> gpui::Div {
    use crate::design::colors::{FEMININE, FEMININE_CONTENT, MASCULINE, MASCULINE_CONTENT};
    let target = score.clamp(0., 100.) as f32;
    let feminine = if result.score_profile == "masculinization" {
        100. - target
    } else {
        target
    };
    let scores = [100. - feminine, feminine];
    let sizes = scores.map(|s| 76. + s * 1.76);
    let travels = scores.map(|s| 22. + (1. - s / 100.) * 42.);
    let centers = [
        (-travels[0], travels[0] * 0.82),
        (travels[1], -travels[1] * 0.82),
    ];
    let min_x = (centers[0].0 - sizes[0] / 2.).min(centers[1].0 - sizes[1] / 2.);
    let max_x = (centers[0].0 + sizes[0] / 2.).max(centers[1].0 + sizes[1] / 2.);
    let min_y = (centers[0].1 - sizes[0] / 2.).min(centers[1].1 - sizes[1] / 2.);
    let max_y = (centers[0].1 + sizes[0] / 2.).max(centers[1].1 + sizes[1] / 2.);
    let width =
        crate::navigation::ShellLayout::new(window.viewport_size().width.into()).body_width - 40.;
    let scale = ((width - 40.).max(0.) / (max_x - min_x))
        .max(1.)
        .min((288. / (max_y - min_y)).max(1.));
    let mut chart = div().relative().w_full().h(px(304.)).flex_none();
    for (index, (fill, text)) in [(MASCULINE, MASCULINE_CONTENT), (FEMININE, FEMININE_CONTENT)]
        .into_iter()
        .enumerate()
    {
        let size = sizes[index] * scale;
        chart = chart.child(
            div()
                .absolute()
                .left(px(width / 2.
                    + (centers[index].0 - (min_x + max_x) / 2.) * scale
                    - size / 2.))
                .top(px(
                    152. + (centers[index].1 - (min_y + max_y) / 2.) * scale - size / 2.
                ))
                .size(px(size))
                .rounded_full()
                .bg(rgba(fill.to_rgba()))
                .text_color(rgba(text.to_rgba()))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(
                    (34. + 18. * (scores[index] / 100.).sqrt()).min((size - 28.) / 3.2)
                ))
                .font_weight(FontWeight::BLACK)
                .child(format!("{:.1}%", scores[index])),
        );
    }
    chart
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn mounting_analysis_and_rendering_results_never_opens_capture(cx: &mut gpui::TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| Analysis::new(cx));
        view.update(cx, |view, cx| {
            assert!(view.session.is_none());
            assert!(view.poll.is_none());
            view.state = Some(SessionState::Complete(
                crate::result::AnalysisResult::parse(include_str!(
                    "../../tests/fixtures/native-masculinization.json"
                ))
                .unwrap(),
            ));
            view.player = Some(
                crate::playback::Playback::new(std::sync::Arc::new(crate::recording::Recording {
                    samples: vec![0.; 100],
                    sample_rate: 100,
                    channels: 1,
                }))
                .unwrap(),
            );
            view.player_expanded = true;
            cx.notify();
        });
        view.update_in(cx, |view, window, cx| {
            view.open_detail(
                Some(super::super::result_details::DetailPage::Rules),
                window,
                cx,
            );
        });
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            view.open_detail(
                Some(super::super::result_details::DetailPage::Article(
                    crate::knowledge::ArticleKey::LowPitchNatural,
                )),
                window,
                cx,
            );
        });
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            view.open_detail(None, window, cx);
            assert!(view.session.is_none());
        });
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            assert!(view.session.is_none());
            view.cancel(cx);
            assert!(matches!(view.state, Some(SessionState::Complete(_))));
            let status = view.player.as_ref().unwrap().status();
            assert!(!status.opened);
            assert!(!status.playing);
        });
    }
}
