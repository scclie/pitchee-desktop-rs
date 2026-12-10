use super::{
    about,
    settings::{GOALS, MENU, PALETTES, goal_card, menu_card, palette_card},
    source_card::{circle, icon, spacer, text},
};
use crate::{
    assets::Icon,
    design::{
        colors::{FEMININE, INSIGHT_TEAL},
        palette::Palette,
        theme::{ThemeRole, ThemeScheme},
        typography::*,
    },
    navigation::{MorePage, SettingsPage, appearance_mode},
    passages::{OFFICIAL, PassageChange, PassageSettings, PassageSource, trim_passage},
    preferences::VoicePreference,
};
use gpui::{
    Context, Div, EventEmitter, FocusHandle, FontWeight, KeyDownEvent, Render, ScrollHandle,
    Window, div, prelude::*, px, rgba,
};

pub struct PreferenceRequested(pub VoicePreference);
pub struct PaletteRequested(pub Palette);
pub struct PassageRequested(pub PassageChange);
pub struct AdvancedRequested(pub Option<crate::advanced::AdvancedUpdate>);

const MENU_ITEMS: [(&str, Icon, MorePage); 5] = [
    ("Spectrum", Icon::Spectrum, MorePage::Spectrum),
    ("Voice Library", Icon::Book, MorePage::KnowledgeBase),
    ("Piano Keys", Icon::Piano, MorePage::Piano),
    ("Voice Health", Icon::VoiceHealth, MorePage::VoiceHealth),
    ("Settings", Icon::Settings, MorePage::Settings),
];

pub struct More {
    piano: Option<gpui::Entity<super::piano::Piano>>,
    article: Option<crate::knowledge::ArticleKey>,
    page: MorePage,
    settings: SettingsPage,
    goal: VoicePreference,
    pending: Option<VoicePreference>,
    error: Option<String>,
    request_in_view: bool,
    palette: Palette,
    palette_pending: Option<Palette>,
    palette_error: Option<String>,
    palette_request_in_view: bool,
    pub(super) focus: [FocusHandle; 11],
    pub(super) advanced: crate::advanced::AdvancedSettings,
    pub(super) advanced_defaults: crate::advanced::AdvancedSettings,
    pub(super) advanced_draft: Option<super::advanced::Draft>,
    pub(super) advanced_local_edits: [bool; 7],
    pub(super) thread_cap: usize,
    pub(super) advanced_busy: bool,
    pub(super) advanced_error: Option<String>,
    pub(super) advanced_drag: Option<usize>,
    pub(super) advanced_bounds: [gpui::Bounds<gpui::Pixels>; 6],
    passages: PassageSettings,
    passage_pending: Option<PassageChange>,
    passage_busy: bool,
    passage_request_in_view: bool,
    passage_error: Option<String>,
    editor: Option<gpui::Entity<super::text_input::TextInput>>,
    editor_subscription: Option<gpui::Subscription>,
    captured_draft: Option<(gpui::EntityId, u64)>,
    scroll: ScrollHandle,
    bounds_observer: Option<gpui::Subscription>,
    activation_observer: Option<gpui::Subscription>,
}

impl EventEmitter<PreferenceRequested> for More {}
impl EventEmitter<PaletteRequested> for More {}
impl EventEmitter<PassageRequested> for More {}
impl EventEmitter<AdvancedRequested> for More {}

impl More {
    pub fn new(
        goal: VoicePreference,
        pending: Option<VoicePreference>,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            piano: None,
            article: None,
            page: MorePage::Menu,
            settings: SettingsPage::Menu,
            goal,
            pending,
            error,
            request_in_view: false,
            palette: Palette::default(),
            palette_pending: None,
            palette_error: None,
            palette_request_in_view: false,
            focus: std::array::from_fn(|i| {
                cx.focus_handle().tab_index(4 + i as isize).tab_stop(true)
            }),
            scroll: ScrollHandle::new(),
            bounds_observer: None,
            activation_observer: None,
            passages: PassageSettings::default(),
            passage_pending: None,
            passage_busy: false,
            passage_request_in_view: false,
            passage_error: None,
            editor: None,
            editor_subscription: None,
            captured_draft: None,
            advanced: crate::advanced::AdvancedSettings::default(),
            advanced_defaults: crate::advanced::AdvancedSettings::default(),
            advanced_draft: None,
            advanced_local_edits: [false; 7],
            thread_cap: 1,
            advanced_busy: false,
            advanced_error: None,
            advanced_drag: None,
            advanced_bounds: [gpui::Bounds::default(); 6],
        }
    }

    pub fn palette(&self) -> Palette {
        self.palette
    }

    pub(crate) fn advanced_saved(
        &mut self,
        settings: crate::advanced::AdvancedSettings,
        cap: usize,
        busy: bool,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.advanced_error.is_none()
            && error.is_some()
            && self.page == MorePage::Settings
            && self.settings == SettingsPage::Advanced
        {
            // reveal the paused writer without moving focus or scrolling a different route
            self.scroll.scroll_to_bottom();
        }
        if let Some(draft) = &mut self.advanced_draft {
            let confirmed = super::advanced::Draft::new(settings);
            // a remounted composition may predate retained writes from the disposed view
            for (field, value) in draft.values.iter_mut().enumerate() {
                if !self.advanced_local_edits[field] {
                    *value = confirmed.values[field];
                }
            }
            if !self.advanced_local_edits[6] {
                draft.style = confirmed.style;
            }
        }
        self.advanced = settings;
        self.thread_cap = cap;
        self.advanced_busy = busy;
        self.advanced_error = error;
        cx.notify();
    }

    pub(super) fn advanced_enabled(&self) -> bool {
        self.pending.is_none() && self.palette_pending.is_none() && !self.passage_busy
    }

    pub(crate) fn passages_saved(
        &mut self,
        settings: PassageSettings,
        pending: bool,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.passage_pending.is_some() && !pending {
            if self.passage_request_in_view && error.is_some() {
                self.scroll.scroll_to_bottom();
            }
            self.passage_request_in_view = false;
            if error.is_none() {
                if let (Some((id, revision)), Some(editor)) =
                    (self.captured_draft.take(), &self.editor)
                    && editor.entity_id() == id
                {
                    editor.update(cx, |editor, cx| {
                        editor.normalize_saved(revision, &settings.custom_text, cx)
                    });
                }
            } else {
                self.captured_draft = None;
            }
            self.passage_pending = None;
        }
        self.passages = settings;
        self.passage_busy = pending;
        self.passage_error = error;
        if let Some(editor) = &self.editor {
            editor.update(cx, |editor, _| editor.palette = self.palette);
        }
        cx.notify();
    }

    fn passage_source(&self) -> PassageSource {
        match self.passage_pending {
            Some(PassageChange::Source(source)) => source,
            _ => self.passages.source,
        }
    }

    fn custom_saved(&self, cx: &gpui::App) -> bool {
        !trim_passage(&self.passages.custom_text).is_empty()
            && self.passage_pending.is_none()
            && self
                .editor
                .as_ref()
                .is_some_and(|editor| editor.read(cx).content.as_ref() == self.passages.custom_text)
    }

    fn focus_control(&self, index: usize, window: &mut Window, cx: &Context<Self>) {
        if self.settings == SettingsPage::Passages
            && self.passage_source() == PassageSource::Custom
            && index == 3
        {
            if let Some(editor) = &self.editor {
                editor.read(cx).focus.focus(window);
            }
        } else {
            self.focus[index].focus(window);
        }
    }

    pub(crate) fn saved(
        &mut self,
        goal: VoicePreference,
        pending: Option<VoicePreference>,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.request_in_view && self.pending.is_some() && pending.is_none() {
            if error.is_some() {
                self.scroll.scroll_to_bottom();
            }
            self.request_in_view = false;
        }
        self.goal = goal;
        self.pending = pending;
        self.error = error;
        cx.notify();
    }

    pub(crate) fn palette_saved(
        &mut self,
        palette: Palette,
        pending: Option<Palette>,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.palette_request_in_view && self.palette_pending.is_some() && pending.is_none() {
            if error.is_some() {
                self.scroll.scroll_to_bottom();
            }
            self.palette_request_in_view = false;
        }
        self.palette = palette;
        self.palette_pending = pending;
        self.palette_error = error;
        cx.notify();
    }

    fn route(
        &mut self,
        page: MorePage,
        settings: SettingsPage,
        focus: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if page != MorePage::Piano {
            if let Some(piano) = self.piano.take() {
                piano.update(cx, |piano, cx| piano.stop(cx));
            }
        } else if self.piano.is_none() {
            self.piano = Some(cx.new(super::piano::Piano::new));
        }
        self.page = page;
        self.settings = settings;
        self.advanced_drag = None;
        if page != MorePage::Settings {
            self.advanced_draft = None;
            self.advanced_local_edits = [false; 7];
        } else if self.advanced_draft.is_none() {
            self.advanced_draft = Some(super::advanced::Draft::new(self.advanced));
        }
        self.passage_request_in_view = false;
        if page != MorePage::Settings {
            self.editor = None;
            self.editor_subscription = None;
        } else if self.editor.is_none() {
            let editor = cx
                .new(|cx| super::text_input::TextInput::new(self.passages.custom_text.clone(), cx));
            self.editor_subscription = Some(
                cx.subscribe(&editor, |_, _, _: &super::text_input::Edited, cx| {
                    cx.notify()
                }),
            );
            self.editor = Some(editor);
        }
        self.request_in_view = false;
        self.palette_request_in_view = false;
        self.scroll = ScrollHandle::new();
        self.focus[focus].focus(window);
        cx.notify();
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == MorePage::KnowledgeBase
            && let Some(article) = self.article.take()
        {
            self.scroll = ScrollHandle::new();
            let index = crate::knowledge::ARTICLES
                .iter()
                .position(|key| *key == article)
                .unwrap_or(0)
                + 1;
            self.focus[index].focus(window);
            cx.notify();
            return;
        }
        if self.page == MorePage::Settings && self.settings != SettingsPage::Menu {
            let from_about = self.settings == SettingsPage::About;
            let focus = SettingsPage::CHILDREN
                .iter()
                .position(|p| *p == self.settings)
                .unwrap()
                + 1;
            self.route(MorePage::Settings, SettingsPage::Menu, focus, window, cx);
            if from_about {
                // top alignment also works before a fresh handle has overflow bounds
                self.scroll.scroll_to_top_of_item(focus * 2);
            } else {
                self.scroll.scroll_to_item(focus * 2);
            }
        } else if self.page != MorePage::Menu {
            let focus = match self.page {
                MorePage::Spectrum => 1,
                MorePage::KnowledgeBase => 2,
                MorePage::Piano => 3,
                MorePage::VoiceHealth => 4,
                _ => 5,
            };
            self.route(MorePage::Menu, SettingsPage::Menu, focus, window, cx);
            self.scroll.scroll_to_item(match focus {
                1 => 2,
                2 => 4,
                3 | 4 => 6,
                _ => 8,
            });
        }
    }

    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index == 0 {
            self.back(window, cx);
            return;
        }
        match (self.page, self.settings) {
            (MorePage::KnowledgeBase, _) => {
                self.article = if let Some(article) = self.article {
                    article.related().get(index - 1).map(|(_, key)| *key)
                } else {
                    crate::knowledge::ARTICLES.get(index - 1).copied()
                };
                self.scroll = ScrollHandle::new();
                self.focus[0].focus(window);
                cx.notify();
            }
            (MorePage::Menu, _) => {
                let page = MENU_ITEMS[index - 1].2;
                self.route(page, SettingsPage::Menu, 0, window, cx);
            }
            (MorePage::Settings, SettingsPage::Menu) => self.route(
                MorePage::Settings,
                SettingsPage::CHILDREN[index - 1],
                0,
                window,
                cx,
            ),
            (MorePage::Settings, SettingsPage::VoiceGoal)
                if self.pending.is_none()
                    && !self.advanced_busy
                    && self.palette_pending.is_none()
                    && self.passage_pending.is_none()
                    && !self.passage_busy =>
            {
                let preference = GOALS[index - 1].preference;
                self.focus[index].focus(window);
                if preference != self.goal {
                    self.pending = Some(preference);
                    self.error = None;
                    self.request_in_view = true;
                    self.scroll.scroll_to_bottom();
                    cx.emit(PreferenceRequested(preference));
                    cx.notify();
                }
            }
            (MorePage::Settings, SettingsPage::Theme)
                if self.pending.is_none()
                    && !self.advanced_busy
                    && self.palette_pending.is_none()
                    && self.passage_pending.is_none()
                    && !self.passage_busy =>
            {
                let palette = PALETTES[index - 1].0;
                self.focus[index].focus(window);
                if palette != self.palette {
                    self.palette_pending = Some(palette);
                    self.palette_error = None;
                    self.palette_request_in_view = true;
                    cx.emit(PaletteRequested(palette));
                    cx.notify();
                }
            }
            (MorePage::Settings, SettingsPage::Passages) => {
                self.focus_control(index, window, cx);
                if self.pending.is_some()
                    || self.advanced_busy
                    || self.palette_pending.is_some()
                    || self.passage_pending.is_some()
                    || self.passage_busy
                {
                    return;
                }
                let change = match index {
                    1 if self.passages.source != PassageSource::Official => {
                        PassageChange::Source(PassageSource::Official)
                    }
                    2 if self.passages.source != PassageSource::Custom => {
                        PassageChange::Source(PassageSource::Custom)
                    }
                    3..=8
                        if self.passages.source == PassageSource::Official
                            && self.passages.official_index != index - 3 =>
                    {
                        PassageChange::OfficialIndex(index - 3)
                    }
                    4 if self.passages.source == PassageSource::Custom => {
                        let Some(editor) = &self.editor else {
                            return;
                        };
                        let draft = editor.read(cx);
                        if trim_passage(&draft.content).is_empty() {
                            return;
                        }
                        self.captured_draft = Some((editor.entity_id(), draft.revision));
                        PassageChange::CustomText(draft.content.to_string())
                    }
                    _ => return,
                };
                self.passage_pending = Some(change.clone());
                self.passage_request_in_view = true;
                self.passage_error = None;
                cx.emit(PassageRequested(change));
                cx.notify();
            }
            (MorePage::Settings, SettingsPage::About) => {
                if let Some(url) = about::LINKS.get(index - 1) {
                    self.focus[index].focus(window);
                    cx.open_url(url);
                }
            }
            (MorePage::Settings, SettingsPage::Advanced) if self.advanced_enabled() => {
                self.focus[index].focus(window);
                match index {
                    1 => {
                        let style = self.advanced_draft.as_ref().unwrap().style;
                        let mut draft = super::advanced::Draft::new(self.advanced_defaults);
                        draft.style = style;
                        self.advanced_draft = Some(draft);
                        self.advanced_local_edits[..6].fill(true);
                        self.advanced_busy = true;
                        cx.emit(AdvancedRequested(Some(
                            crate::advanced::AdvancedUpdate::Reset,
                        )));
                    }
                    2 | 3 => {
                        let style = if index == 2 {
                            crate::advanced::PitchChartStyle::Curve
                        } else {
                            crate::advanced::PitchChartStyle::Dots
                        };
                        let draft = self.advanced_draft.as_mut().unwrap();
                        if draft.style != style {
                            draft.style = style;
                            self.advanced_local_edits[6] = true;
                            self.advanced_busy = true;
                            cx.emit(AdvancedRequested(Some(
                                crate::advanced::AdvancedUpdate::ChartStyle(style),
                            )));
                        }
                    }
                    10 if self.advanced_error.is_some() => cx.emit(AdvancedRequested(None)),
                    _ => {}
                }
                cx.notify();
            }
            _ => {}
        }
    }

    fn controls(&self) -> std::ops::RangeInclusive<usize> {
        match (self.page, self.settings) {
            (MorePage::KnowledgeBase, _) => 0..=self.article.map_or(10, |key| key.related().len()),
            (MorePage::Menu, _) => 1..=5,
            (MorePage::Settings, SettingsPage::Menu) => 0..=7,
            (MorePage::Settings, SettingsPage::VoiceGoal) => 0..=2,
            (MorePage::Settings, SettingsPage::Theme) => 0..=6,
            (MorePage::Settings, SettingsPage::About) => 0..=6,
            (MorePage::Settings, SettingsPage::Advanced) => {
                0..=if self.advanced_error.is_some() { 10 } else { 9 }
            }
            (MorePage::Settings, SettingsPage::Passages) => {
                0..=if self.passage_source() == PassageSource::Official {
                    8
                } else {
                    4
                }
            }
            _ => 0..=0,
        }
    }

    fn reveal(&self, index: usize) {
        if self.page == MorePage::Settings && self.settings == SettingsPage::Advanced {
            // top alignment survives a footer height change before its new viewport is measured
            self.scroll.scroll_to_top_of_item(match index {
                0 => 0,
                1 => 2,
                2 | 3 => 4,
                4..=7 => index + 2,
                8 | 9 => index + 5,
                _ => 16,
            });
            return;
        }
        if self.page == MorePage::Settings
            && self.settings == SettingsPage::Passages
            && self.passage_source() == PassageSource::Custom
            && index >= 3
        {
            self.scroll
                .scroll_to_top_of_item(if index == 3 { 6 } else { 8 });
            return;
        }
        let item = match (self.page, self.settings, index) {
            (_, _, 0) => 0,
            (MorePage::KnowledgeBase, _, index) => self
                .article
                .map_or(index + 2 + usize::from(index >= 8), |key| {
                    1 + super::knowledge::paragraphs(key).len() + index
                }),
            (MorePage::Settings, SettingsPage::Passages, 1 | 2) => 4,
            (MorePage::Settings, SettingsPage::Passages, index) => {
                if self.passage_source() == PassageSource::Official {
                    index + 3
                } else if index == 3 {
                    6
                } else {
                    8
                }
            }
            (MorePage::Settings, SettingsPage::About, index) => about::LINK_ITEMS[index - 1],
            (MorePage::Menu, _, 1) => 2,
            (MorePage::Menu, _, 2) => 4,
            (MorePage::Menu, _, 3 | 4) => 6,
            (MorePage::Menu, _, _) => 8,
            _ => index * 2,
        };
        self.scroll.scroll_to_item(item);
    }

    pub(crate) fn reveal_focused_control(&self, window: &Window, cx: &mut Context<Self>) {
        if self.settings == SettingsPage::Passages
            && self
                .editor
                .as_ref()
                .is_some_and(|editor| editor.read(cx).focus.is_focused(window))
        {
            self.reveal(3);
            cx.notify();
            return;
        }
        if let Some(index) = self.controls().find(|i| self.focus[*i].is_focused(window)) {
            self.reveal(index);
            cx.notify();
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == MorePage::Settings
            && self.settings == SettingsPage::Passages
            && self
                .editor
                .as_ref()
                .is_some_and(|editor| editor.read(cx).focus.is_focused(window))
        {
            match event.keystroke.key.as_str() {
                "escape" if !event.is_held => self.back(window, cx),
                "left" if event.keystroke.modifiers.alt && !event.is_held => self.back(window, cx),
                "tab" => {
                    if event.keystroke.modifiers.shift {
                        window.focus_prev();
                    } else {
                        window.focus_next();
                    }
                    self.reveal_focused_control(window, cx);
                }
                _ => return,
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let Some(index) = self.controls().find(|i| self.focus[*i].is_focused(window)) else {
            return;
        };
        match event.keystroke.key.as_str() {
            "left" | "right" | "home" | "end"
                if self.page == MorePage::Settings
                    && self.settings == SettingsPage::Advanced
                    && (4..=9).contains(&index)
                    && !event.keystroke.modifiers.alt =>
            {
                if self.advanced_enabled() {
                    let field = index - 4;
                    let (min, max) = super::advanced::range(field, self.thread_cap);
                    // integer rate drafts would round a fractional keyboard increment back to itself
                    let step = if matches!(field, 4 | 5) {
                        1.
                    } else {
                        (max - min) / 100.
                    };
                    let current = self.advanced_draft.as_ref().unwrap().values[field];
                    let value = match event.keystroke.key.as_str() {
                        "home" => min,
                        "end" => max,
                        "left" => current - step,
                        _ => current + step,
                    };
                    self.advanced_value(field, value, cx);
                }
            }
            "escape" if !event.is_held && self.page != MorePage::Menu => self.back(window, cx),
            "left"
                if event.keystroke.modifiers.alt
                    && !event.is_held
                    && self.page != MorePage::Menu =>
            {
                self.back(window, cx)
            }
            "enter" | "space" if !event.is_held => self.activate(index, window, cx),
            "tab" => {
                if event.keystroke.modifiers.shift {
                    window.focus_prev();
                } else {
                    window.focus_next();
                }
                self.reveal_focused_control(window, cx);
            }
            "up" | "down" if !event.is_held => {
                let range = self.controls();
                let next = if event.keystroke.key == "up" {
                    index.saturating_sub(1).max(*range.start())
                } else {
                    (index + 1).min(*range.end())
                };
                self.focus_control(next, window, cx);
                self.reveal(next);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn control(
        &self,
        card: Div,
        id: &'static str,
        index: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let disabled = self.advanced_busy
            && self.page == MorePage::Settings
            && matches!(
                self.settings,
                SettingsPage::VoiceGoal | SettingsPage::Theme | SettingsPage::Passages
            )
            && index != 0;
        card.opacity(if disabled { 0.38 } else { 1. })
            .id(id)
            .debug_selector(move || id.into())
            .track_focus(&self.focus[index])
            .cursor_pointer()
            .focus(|card| {
                card.shadow(vec![gpui::BoxShadow {
                    color: rgba(
                        ThemeScheme::new(self.palette, appearance_mode(window.appearance()))
                            .color(ThemeRole::Primary)
                            .to_rgba(),
                    )
                    .into(),
                    offset: gpui::point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(2.),
                }])
            })
            .on_click(cx.listener(move |this, event, window, cx| {
                // keydown owns activation so a synthetic keyup click cannot activate the next route
                if matches!(event, gpui::ClickEvent::Mouse(_)) {
                    cx.stop_propagation();
                    this.activate(index, window, cx);
                }
            }))
    }
}

impl Render for More {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.activation_observer.is_none() {
            self.activation_observer =
                Some(cx.observe_window_activation(window, |this, window, cx| {
                    if !window.is_window_active() {
                        this.cancel_advanced_drag(cx);
                    }
                }));
        }
        if self.bounds_observer.is_none() {
            self.bounds_observer = Some(cx.observe_window_bounds(window, |this, window, cx| {
                if this.page == MorePage::Settings && this.settings == SettingsPage::About {
                    if let Some(index) = this.controls().find(|i| this.focus[*i].is_focused(window))
                    {
                        // top alignment does not depend on the shell footer's previous height
                        this.scroll.scroll_to_top_of_item(if index == 0 {
                            0
                        } else {
                            about::LINK_ITEMS[index - 1]
                        });
                    }
                    cx.notify();
                }
                if this.page == MorePage::Settings
                    && matches!(
                        this.settings,
                        SettingsPage::Passages | SettingsPage::Advanced
                    )
                {
                    this.reveal_focused_control(window, cx);
                }
            }));
        }
        let scheme = ThemeScheme::new(self.palette, appearance_mode(window.appearance()));
        let color = |role| rgba(scheme.color(role).to_rgba());
        let title = match self.page {
            MorePage::Menu => "More",
            MorePage::Spectrum => "Spectrum",
            MorePage::Piano => "Piano Keys",
            MorePage::VoiceHealth => "Voice Health",
            MorePage::KnowledgeBase => self.article.map_or("Voice Library", |key| key.title()),
            MorePage::Settings => self.settings.title(),
        };
        let mut heading = div().flex().items_center().gap(px(12.)).flex_none();
        if self.page != MorePage::Menu {
            heading = heading.child(
                self.control(
                    div()
                        .size(px(48.))
                        .rounded_full()
                        .bg(color(ThemeRole::PrimaryContainer))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(
                            Icon::ArrowBack,
                            34.,
                            color(ThemeRole::OnPrimaryContainer),
                        )),
                    "more-back",
                    0,
                    window,
                    cx,
                ),
            );
        }
        heading = heading.child(
            text(title, HEADLINE_MEDIUM, FontWeight::BOLD)
                .flex_1()
                .min_w(px(0.)),
        );
        let mut body = div()
            .id("more-scroll")
            .debug_selector(|| "more-scroll".into())
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(20.))
            .py(px(24.))
            .flex()
            .flex_col()
            .on_key_down(cx.listener(Self::key))
            .on_scroll_wheel(cx.listener(|this, _: &gpui::ScrollWheelEvent, window, cx| {
                if this.page == MorePage::Settings
                    && this.settings == SettingsPage::Passages
                    && this.passage_source() == PassageSource::Custom
                    && (this.focus[4].is_focused(window)
                        || this
                            .editor
                            .as_ref()
                            .is_some_and(|editor| editor.read(cx).focus.is_focused(window)))
                {
                    // reveal after the scroll container applies its offset so focus stays reachable
                    cx.defer_in(window, |this, window, cx| {
                        this.reveal_focused_control(window, cx)
                    });
                }
            }))
            .child(heading);
        match (self.page, self.settings) {
            (MorePage::Piano, _) => {
                if let Some(piano) = &self.piano {
                    piano.update(cx, |piano, _| {
                        piano.palette = self.palette;
                        piano.parent_scroll = self.scroll.clone();
                    });
                    body = body.child(spacer(18.)).child(piano.clone());
                }
            }
            (MorePage::Settings, SettingsPage::Advanced) => {
                body = body.children(self.advanced_content(&scheme, window, cx));
            }
            (MorePage::Menu, _) => {
                body = body.child(spacer(18.));
                for (index, id, role, alpha) in [
                    (1, "more-spectrum", ThemeRole::Primary, 0.16),
                    (2, "more-library", ThemeRole::Secondary, 0.18),
                ] {
                    let (label, glyph, _) = MENU_ITEMS[index - 1];
                    let card = div()
                        .h(px(204.))
                        .w_full()
                        .flex_none()
                        .rounded(px(28.))
                        .bg(color(ThemeRole::SurfaceContainerLow))
                        .p(px(22.))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .child(circle(glyph, 42., 24., color(role), alpha))
                                .child(div().flex_1())
                                .child(circle(
                                    Icon::ChevronRight,
                                    38.,
                                    20.,
                                    color(ThemeRole::OnSurface),
                                    0.10,
                                )),
                        )
                        .child(div().flex_1())
                        .child(text(label, HEADLINE_MEDIUM, FontWeight::BLACK));
                    body = body
                        .child(self.control(card, id, index, window, cx))
                        .child(spacer(if index == 1 { 12. } else { 18. }));
                }
                let mut pair = div().flex().gap(px(12.)).flex_none();
                for (index, id, tint) in [
                    (3, "more-piano", FEMININE),
                    (4, "more-health", INSIGHT_TEAL),
                ] {
                    let (label, glyph, _) = MENU_ITEMS[index - 1];
                    let tint = rgba(tint.to_rgba());
                    let card = div()
                        .flex_1()
                        .min_w(px(0.))
                        .h(px(224.))
                        .rounded(px(28.))
                        .bg(color(ThemeRole::SurfaceContainerLow))
                        .p(px(18.))
                        .flex()
                        .flex_col()
                        .child(circle(glyph, 44., 25., tint, 0.16))
                        .child(div().flex_1())
                        .child(text(label, TITLE_LARGE, FontWeight::BOLD).line_clamp(2))
                        .child(spacer(14.))
                        .child(icon(Icon::ChevronRight, 21., tint));
                    pair = pair.child(self.control(card, id, index, window, cx));
                }
                let link = div()
                    .w_full()
                    .h(px(72.))
                    .flex_none()
                    .rounded(px(28.))
                    .bg(color(ThemeRole::SurfaceContainerLow))
                    .px(px(18.))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(icon(MENU_ITEMS[4].1, 25., color(ThemeRole::Primary)))
                    .child(text(MENU_ITEMS[4].0, TITLE_LARGE, FontWeight::BOLD).flex_1())
                    .child(icon(
                        Icon::ChevronRight,
                        21.,
                        color(ThemeRole::OnSurfaceVariant),
                    ));
                body = body
                    .child(pair)
                    .child(spacer(18.))
                    .child(self.control(link, "more-settings", 5, window, cx))
                    .child(spacer(24.));
            }
            (MorePage::Settings, SettingsPage::Menu) => {
                body = body.child(spacer(20.));
                for (i, (page, id, glyph, role)) in MENU.into_iter().enumerate() {
                    body = body.child(self.control(
                        menu_card(page, glyph, color(role), &scheme),
                        id,
                        i + 1,
                        window,
                        cx,
                    ));
                    if i < 6 {
                        body = body.child(spacer(10.));
                    }
                }
                body = body.child(spacer(24.));
            }
            (MorePage::Settings, SettingsPage::Theme) => {
                body = body.child(spacer(24.));
                for (i, (palette, label, id)) in PALETTES.into_iter().enumerate() {
                    body = body.child(self.control(
                        palette_card(palette, label, palette == self.palette, &scheme),
                        id,
                        i + 1,
                        window,
                        cx,
                    ));
                    if i < 5 {
                        body = body.child(spacer(10.));
                    }
                }
                if let Some(palette) = self.palette_pending {
                    body = body.child(
                        div()
                            .id("theme-pending")
                            .debug_selector(|| "theme-pending".into())
                            .mt(px(12.))
                            .child(format!("saving {} theme", palette.storage_id())),
                    );
                } else if let Some(error) = &self.palette_error {
                    body = body.child(
                        div()
                            .id("theme-error")
                            .debug_selector(|| "theme-error".into())
                            .mt(px(12.))
                            .text_color(color(ThemeRole::Error))
                            .child(format!(
                                "could not save theme: {error} — choose again to retry"
                            )),
                    );
                }
            }
            (MorePage::Settings, SettingsPage::VoiceGoal) => {
                body = body.child(spacer(24.));
                for (i, style) in GOALS.iter().enumerate() {
                    body = body.child(self.control(
                        goal_card(style, self.goal == style.preference, &scheme),
                        if i == 0 {
                            "goal-feminine"
                        } else {
                            "goal-masculine"
                        },
                        i + 1,
                        window,
                        cx,
                    ));
                    if i == 0 {
                        body = body.child(spacer(12.));
                    }
                }
                if let Some(preference) = self.pending {
                    body = body.child(
                        div()
                            .id("goal-pending")
                            .debug_selector(|| "goal-pending".into())
                            .mt(px(12.))
                            .child(format!("saving {} voice goal", preference.raw_value())),
                    );
                } else if let Some(error) = &self.error {
                    body = body.child(
                        div()
                            .id("goal-error")
                            .debug_selector(|| "goal-error".into())
                            .mt(px(12.))
                            .text_color(color(ThemeRole::Error))
                            .child(format!(
                                "could not save voice goal: {error} — choose again to retry"
                            )),
                    );
                }
            }
            (MorePage::Settings, SettingsPage::Passages) => {
                body = body
                    .child(spacer(24.))
                    .child(super::passages::heading())
                    .child(spacer(10.));
                let selected = self.passage_source();
                if selected == PassageSource::Official
                    && self
                        .editor
                        .as_ref()
                        .is_some_and(|editor| editor.read(cx).focus.is_focused(window))
                {
                    // a failed optimistic source switch can remove the focused editor from this route
                    self.focus[2].focus(window);
                }
                body = body
                    .child(super::passages::segments(
                        selected,
                        &scheme,
                        |card, id, index| {
                            self.control(card, id, index, window, cx).into_any_element()
                        },
                    ))
                    .child(spacer(12.));
                if selected == PassageSource::Official {
                    for (i, passage) in OFFICIAL.iter().enumerate() {
                        body = body.child(self.control(
                            super::passages::official_row(
                                *passage,
                                i == self.passages.official_index,
                                &scheme,
                            ),
                            super::passages::ROW_IDS[i],
                            i + 3,
                            window,
                            cx,
                        ));
                    }
                } else if let Some(editor) = self.editor.clone() {
                    editor.update(cx, |editor, _| editor.palette = self.palette);
                    let draft = editor.read(cx);
                    let enabled = !trim_passage(&draft.content).is_empty()
                        && self.passage_pending.is_none()
                        && !self.passage_busy
                        && self.pending.is_none()
                        && self.palette_pending.is_none();
                    let saved = self.custom_saved(cx);
                    body = body.child(editor).child(spacer(10.)).child(self.control(
                        super::passages::save_button(enabled, &scheme),
                        "passage-save",
                        4,
                        window,
                        cx,
                    ));
                    if saved {
                        body = body.child(super::passages::saved_label(&scheme));
                    }
                }
                if let Some(error) = &self.passage_error {
                    body = body.child(
                        div()
                            .id("passage-error")
                            .debug_selector(|| "passage-error".into())
                            .mt(px(12.))
                            .text_color(color(ThemeRole::Error))
                            .child(format!(
                                "could not save passage: {error} — choose again to retry"
                            )),
                    );
                }
            }
            (MorePage::KnowledgeBase, _) => {
                body = body
                    .child(spacer(18.))
                    .children(if let Some(key) = self.article {
                        super::knowledge::article(key, &scheme, |card, index, target| {
                            self.control(card, target.path(), index + 1, window, cx)
                                .into_any_element()
                        })
                    } else {
                        super::knowledge::catalog(&scheme, |card, index| {
                            self.control(
                                card,
                                crate::knowledge::ARTICLES[index].path(),
                                index + 1,
                                window,
                                cx,
                            )
                            .into_any_element()
                        })
                    });
            }
            (MorePage::Settings, SettingsPage::About) => {
                body = body.children(about::content(&scheme, |card, id, index| {
                    self.control(card, id, index, window, cx).into_any_element()
                }));
            }
            _ => {
                body = body.child(spacer(24.)).child(
                    text(
                        "this screen is being ported",
                        BODY_LARGE,
                        FontWeight::NORMAL,
                    )
                    .text_color(color(ThemeRole::OnSurfaceVariant)),
                );
            }
        }
        body
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use gpui::{KeyDownEvent, Keystroke, TestAppContext, size};
    use std::{cell::RefCell, rc::Rc};

    #[gpui::test]
    fn voice_library_opens_original_articles_related_reading_and_returns_to_catalog(
        cx: &mut TestAppContext,
    ) {
        use crate::knowledge::ArticleKey;
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        more.update_in(cx, |more, window, cx| {
            more.route(MorePage::KnowledgeBase, SettingsPage::Menu, 0, window, cx);
            assert_eq!(more.controls(), 0..=10);
            more.activate(5, window, cx);
            assert_eq!(more.article, Some(ArticleKey::LowPitchNatural));
            assert_eq!(more.controls(), 0..=1);
        });
        cx.run_until_parked();
        more.update_in(cx, |more, window, cx| {
            more.activate(1, window, cx);
            assert_eq!(more.article, Some(ArticleKey::PitchGuide));
            more.back(window, cx);
            assert_eq!(more.article, None);
            assert_eq!(more.page, MorePage::KnowledgeBase);
            more.back(window, cx);
            assert_eq!(more.page, MorePage::Menu);
        });
    }

    pub(crate) fn open_advanced(more: &mut More, window: &mut Window, cx: &mut Context<More>) {
        more.route(MorePage::Settings, SettingsPage::Advanced, 0, window, cx);
    }

    #[gpui::test]
    fn advanced_raw_composition_lifetime_and_late_error_do_not_move_other_pages(
        cx: &mut TestAppContext,
    ) {
        use crate::advanced::{AdvancedSettings, AdvancedUpdate};
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(320.), px(350.)));
        let mut document = serde_json::json!({});
        AdvancedUpdate::MaxF0(50.).apply(&mut document);
        let confirmed = AdvancedSettings::from_document(&document, 8).unwrap();
        cx.update(|window, cx| {
            more.update(cx, |m, cx| {
                m.route(MorePage::Settings, SettingsPage::Advanced, 5, window, cx);
                m.advanced_value(1, 50., cx);
                m.advanced_saved(confirmed, 8, false, None, cx);
                assert_eq!(m.advanced_draft.as_ref().unwrap().values[1], 50.);
                m.route(MorePage::Settings, SettingsPage::Theme, 2, window, cx);
            })
        });
        cx.run_until_parked();
        let focus = cx.update(|window, cx| window.focused(cx).unwrap());
        let offset = more.read_with(cx, |m, _| m.scroll.offset());
        cx.update(|_, cx| {
            more.update(cx, |m, cx| {
                m.advanced_saved(confirmed, 8, true, Some("save failed".into()), cx)
            })
        });
        cx.run_until_parked();
        assert!(cx.update(|window, _| focus.is_focused(window)));
        assert_eq!(more.read_with(cx, |m, _| m.scroll.offset()), offset);
        cx.update(|window, cx| {
            more.update(cx, |m, cx| {
                m.route(MorePage::Settings, SettingsPage::Advanced, 5, window, cx);
                assert_eq!(m.advanced_draft.as_ref().unwrap().values[1], 50.);
                m.route(MorePage::Menu, SettingsPage::Menu, 1, window, cx);
                m.route(MorePage::Settings, SettingsPage::Advanced, 5, window, cx);
                assert_eq!(m.advanced_draft.as_ref().unwrap().values[1], 70.);
            })
        });
    }

    #[gpui::test]
    fn custom_segment_forward_tab_reveals_entire_editor_without_resize(cx: &mut TestAppContext) {
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(320.), px(350.)));
        cx.update(|window, cx| {
            more.update(cx, |m, cx| {
                m.passages.source = PassageSource::Custom;
                m.route(MorePage::Settings, SettingsPage::Passages, 2, window, cx);
                m.reveal(2);
            })
        });
        cx.run_until_parked();
        let viewport = cx.debug_bounds("more-scroll").unwrap();
        let before = cx.debug_bounds("passage-editor").unwrap();
        assert!(
            before.bottom() > viewport.bottom(),
            "fixture starts with a clipped editor"
        );
        cx.simulate_keystrokes("tab");
        assert!(cx.update(|window, cx| {
            more.read(cx)
                .editor
                .as_ref()
                .unwrap()
                .read(cx)
                .focus
                .is_focused(window)
        }));
        let editor = cx.debug_bounds("passage-editor").unwrap();
        let viewport = cx.debug_bounds("more-scroll").unwrap();
        assert!(
            editor.top() >= viewport.top() && editor.bottom() <= viewport.bottom(),
            "{editor:?} outside {viewport:?}"
        );
    }

    #[gpui::test]
    fn kotlin_whitespace_controls_save_gating_and_confirmed_status(cx: &mut TestAppContext) {
        use gpui::EntityInputHandler;
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(420.), px(1000.)));
        let requests = Rc::new(RefCell::new(Vec::new()));
        let received = requests.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&more, move |_, event: &PassageRequested, _| {
                received.borrow_mut().push(event.0.clone())
            })
        });
        for (text, blank) in [
            ("\u{1c}\u{1d}\u{1e}\u{1f}", true),
            ("\u{85}", false),
            ("\u{2003}", true),
        ] {
            cx.update(|window, cx| {
                more.update(cx, |m, cx| {
                    m.route(MorePage::Menu, SettingsPage::Menu, 5, window, cx);
                    m.passages_saved(
                        PassageSettings {
                            source: PassageSource::Custom,
                            custom_text: text.into(),
                            ..Default::default()
                        },
                        false,
                        None,
                        cx,
                    );
                    m.route(MorePage::Settings, SettingsPage::Passages, 0, window, cx);
                    assert_eq!(m.custom_saved(cx), !blank, "saved status for {text:?}");
                    m.editor.as_ref().unwrap().update(cx, |i, cx| {
                        i.replace_text_in_range(
                            Some(0..text.encode_utf16().count()),
                            text,
                            window,
                            cx,
                        )
                    });
                })
            });
            let count = requests.borrow().len();
            let save = cx.debug_bounds("passage-save").unwrap();
            cx.simulate_click(save.center(), Default::default());
            assert_eq!(
                requests.borrow().len(),
                count + usize::from(!blank),
                "save gating for {text:?}"
            );
            if !blank {
                assert_eq!(
                    requests.borrow().last(),
                    Some(&PassageChange::CustomText("\u{85}".into()))
                );
                cx.update(|_, cx| {
                    more.update(cx, |m, cx| {
                        m.passages_saved(m.passages.clone(), false, None, cx)
                    })
                });
            }
        }
    }

    pub(in crate::ui) fn mounted_editor(
        more: &More,
    ) -> gpui::Entity<super::super::text_input::TextInput> {
        more.editor.clone().unwrap()
    }
    pub(in crate::ui) fn saved_status(more: &More, cx: &gpui::App) -> bool {
        more.custom_saved(cx)
    }
    pub(in crate::ui) fn passage_error(more: &More) -> Option<&str> {
        more.passage_error.as_deref()
    }

    #[gpui::test]
    fn passage_draft_lifetime_pending_revision_and_remount_busy_guard(cx: &mut TestAppContext) {
        use gpui::EntityInputHandler;
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(420.), px(1000.)));
        cx.update(|window, cx| {
            more.update(cx, |m, cx| {
                m.passages.source = PassageSource::Custom;
                m.route(MorePage::Settings, SettingsPage::Passages, 0, window, cx);
            })
        });
        let editor = more.read_with(cx, |m, _| m.editor.clone().unwrap());
        cx.update(|window, cx| {
            editor.update(cx, |i, cx| {
                i.replace_text_in_range(None, "  draft 声  ", window, cx)
            });
            more.update(cx, |m, cx| m.activate(4, window, cx));
            editor.update(cx, |i, cx| i.replace_text_in_range(None, "new", window, cx));
            more.update(cx, |m, cx| {
                m.passages_saved(
                    PassageSettings {
                        source: PassageSource::Custom,
                        custom_text: "draft 声".into(),
                        ..Default::default()
                    },
                    false,
                    None,
                    cx,
                )
            });
        });
        assert_eq!(
            editor.read_with(cx, |i, _| i.content.to_string()),
            "  draft 声  new"
        );
        assert!(!more.read_with(cx, |m, cx| m.custom_saved(cx)));
        cx.update(|window, cx| {
            more.update(cx, |m, cx| {
                m.route(MorePage::Settings, SettingsPage::Theme, 0, window, cx);
                m.palette_saved(Palette::Ocean, None, None, cx);
                m.route(MorePage::Settings, SettingsPage::Passages, 0, window, cx);
            })
        });
        assert_eq!(more.read_with(cx, |m, _| m.editor.clone().unwrap()), editor);
        assert_eq!(
            editor.read_with(cx, |i, _| i.content.to_string()),
            "  draft 声  new"
        );
        let old = editor.downgrade();
        drop(editor);
        cx.update(|window, cx| {
            more.update(cx, |m, cx| {
                m.route(MorePage::Menu, SettingsPage::Menu, 5, window, cx);
                m.passages_saved(m.passages.clone(), true, None, cx);
                m.route(MorePage::Settings, SettingsPage::Passages, 0, window, cx);
                m.activate(4, window, cx);
                assert!(
                    m.passage_pending.is_none(),
                    "remounted settings cannot submit into an existing root write"
                );
            })
        });
        cx.run_until_parked();
        cx.cx.update(|_| {});
        assert!(old.upgrade().is_none());
        assert_eq!(
            more.read_with(cx, |m, cx| m
                .editor
                .as_ref()
                .unwrap()
                .read(cx)
                .content
                .to_string()),
            "draft 声"
        );
    }

    #[gpui::test]
    fn passage_narrow_editor_keys_tab_reveal_and_source_geometry(cx: &mut TestAppContext) {
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(320.), px(400.)));
        cx.update(|window, cx| {
            more.update(cx, |m, cx| {
                m.route(MorePage::Settings, SettingsPage::Passages, 0, window, cx)
            })
        });
        cx.run_until_parked();
        let heading = cx.debug_bounds("passage-heading").unwrap();
        assert!(heading.top() - cx.debug_bounds("more-back").unwrap().bottom() >= px(24.));
        assert_eq!(
            cx.debug_bounds("passage-official").unwrap().size.height,
            px(48.)
        );
        cx.simulate_keystrokes("down down enter");
        cx.update(|_, cx| {
            more.update(cx, |m, cx| {
                m.passages_saved(
                    PassageSettings {
                        source: PassageSource::Custom,
                        ..Default::default()
                    },
                    false,
                    None,
                    cx,
                )
            })
        });
        cx.simulate_keystrokes("tab");
        assert!(cx.update(|window, cx| {
            more.read(cx)
                .editor
                .as_ref()
                .unwrap()
                .read(cx)
                .focus
                .is_focused(window)
        }));
        cx.simulate_input("声\nline");
        cx.simulate_keystrokes("home shift-end backspace enter");
        assert_eq!(
            more.read_with(cx, |m, _| m.settings),
            SettingsPage::Passages
        );
        for width in [600., 599., 320.] {
            cx.simulate_resize(size(px(width), px(350.)));
            cx.run_until_parked();
            let bounds = cx.debug_bounds("passage-editor").unwrap();
            assert!(
                bounds.top() >= px(0.) && bounds.bottom() <= px(350.),
                "{bounds:?}"
            );
        }
        cx.simulate_keystrokes("tab");
        let bounds = cx.debug_bounds("passage-save").unwrap();
        assert!(
            bounds.top() >= px(0.) && bounds.bottom() <= px(350.),
            "{bounds:?}"
        );
        cx.simulate_event(gpui::ScrollWheelEvent {
            position: gpui::point(px(10.), px(10.)),
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(500.))),
            ..Default::default()
        });
        cx.run_until_parked();
        let bounds = cx.debug_bounds("passage-save").unwrap();
        assert!(
            bounds.top() >= px(0.) && bounds.bottom() <= px(350.),
            "focused save remains visible after outer scroll: {bounds:?}"
        );
        cx.simulate_keystrokes("shift-tab escape");
        assert_eq!(more.read_with(cx, |m, _| m.settings), SettingsPage::Menu);
        assert!(cx.update(|window, cx| more.read(cx).focus[4].is_focused(window)));
    }

    #[gpui::test]
    fn passage_narrow_save_failure_is_visible_and_late_errors_do_not_scroll_new_routes(
        cx: &mut TestAppContext,
    ) {
        use gpui::EntityInputHandler;
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(320.), px(350.)));
        cx.update(|window, cx| {
            more.update(cx, |m, cx| {
                m.passages.source = PassageSource::Custom;
                m.route(MorePage::Settings, SettingsPage::Passages, 0, window, cx);
                m.editor.as_ref().unwrap().update(cx, |i, cx| {
                    i.replace_text_in_range(None, "draft", window, cx)
                });
                m.activate(4, window, cx);
            })
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            more.update(cx, |m, cx| {
                m.passages_saved(
                    m.passages.clone(),
                    false,
                    Some("injected failure".into()),
                    cx,
                )
            })
        });
        cx.run_until_parked();
        let error = cx.debug_bounds("passage-error").unwrap();
        assert!(
            error.top() >= px(0.) && error.bottom() <= px(350.),
            "{error:?}"
        );
        cx.update(|window, cx| {
            more.update(cx, |m, cx| {
                m.activate(4, window, cx);
                m.back(window, cx);
            })
        });
        let offset = more.read_with(cx, |m, _| m.scroll.offset());
        cx.update(|_, cx| {
            more.update(cx, |m, cx| {
                m.passages_saved(m.passages.clone(), false, Some("late failure".into()), cx)
            })
        });
        cx.run_until_parked();
        assert_eq!(more.read_with(cx, |m, _| m.scroll.offset()), offset);
        assert_eq!(more.read_with(cx, |m, _| m.settings), SettingsPage::Menu);
    }

    #[gpui::test]
    fn passages_keyboard_all_indices_sources_blank_gating_and_no_keyup_duplicates(
        cx: &mut TestAppContext,
    ) {
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(420.), px(1000.)));
        let requests = Rc::new(RefCell::new(Vec::new()));
        let received = requests.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&more, move |_, event: &PassageRequested, _| {
                received.borrow_mut().push(event.0.clone())
            })
        });
        cx.update(|window, cx| {
            more.update(cx, |m, cx| {
                m.route(MorePage::Settings, SettingsPage::Passages, 0, window, cx)
            })
        });
        cx.simulate_keystrokes("down down down enter");
        assert!(requests.borrow().is_empty());
        for index in 1..6 {
            cx.simulate_keystrokes("down enter enter space");
            assert_eq!(
                requests.borrow().last(),
                Some(&PassageChange::OfficialIndex(index))
            );
            cx.simulate_event(gpui::KeyUpEvent {
                keystroke: Keystroke::parse("enter").unwrap(),
            });
            assert_eq!(requests.borrow().len(), index);
            cx.update(|_, cx| {
                more.update(cx, |m, cx| {
                    let mut settings = m.passages.clone();
                    settings.official_index = index;
                    m.passages_saved(settings, false, None, cx);
                })
            });
        }
        cx.simulate_keystrokes("up up up up up enter");
        assert_eq!(
            requests.borrow().last(),
            Some(&PassageChange::OfficialIndex(0))
        );
        cx.update(|_, cx| {
            more.update(cx, |m, cx| {
                m.passages_saved(PassageSettings::default(), false, None, cx)
            })
        });
        cx.simulate_keystrokes("up enter");
        assert_eq!(
            requests.borrow().last(),
            Some(&PassageChange::Source(PassageSource::Custom))
        );
        cx.update(|_, cx| {
            more.update(cx, |m, cx| {
                m.passages_saved(
                    PassageSettings {
                        source: PassageSource::Custom,
                        ..Default::default()
                    },
                    false,
                    None,
                    cx,
                )
            })
        });
        let count = requests.borrow().len();
        cx.simulate_keystrokes("tab tab enter");
        assert_eq!(
            requests.borrow().len(),
            count,
            "blank custom save does not emit"
        );
        cx.simulate_keystrokes("shift-tab");
        cx.simulate_input("\u{2003}\n  ");
        cx.simulate_keystrokes("tab enter");
        assert_eq!(
            requests.borrow().len(),
            count,
            "unicode whitespace is blank"
        );
        cx.simulate_keystrokes("shift-tab ctrl-a");
        cx.simulate_input("声");
        cx.simulate_keystrokes("tab enter enter space");
        assert_eq!(requests.borrow().len(), count + 1);
        assert_eq!(
            requests.borrow().last(),
            Some(&PassageChange::CustomText("声".into()))
        );
    }

    #[gpui::test]
    fn failed_source_switch_does_not_leave_focus_on_a_hidden_editor(cx: &mut TestAppContext) {
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(420.), px(1000.)));
        cx.update(|window, cx| {
            more.update(cx, |m, cx| {
                m.route(MorePage::Settings, SettingsPage::Passages, 0, window, cx)
            })
        });
        cx.simulate_keystrokes("down down enter tab");
        assert!(cx.update(|window, cx| {
            more.read(cx)
                .editor
                .as_ref()
                .unwrap()
                .read(cx)
                .focus
                .is_focused(window)
        }));
        cx.update(|_, cx| {
            more.update(cx, |m, cx| {
                m.passages_saved(
                    PassageSettings::default(),
                    false,
                    Some("failed source write".into()),
                    cx,
                )
            })
        });
        cx.run_until_parked();
        assert!(cx.update(|window, cx| more.read(cx).focus[2].is_focused(window)));
    }

    #[gpui::test]
    fn rust_port_repository_is_a_separate_link_below_author(cx: &mut TestAppContext) {
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(420.), px(1600.)));
        cx.run_until_parked();
        for id in ["more-settings", "settings-about"] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
        }
        let repository = cx
            .debug_bounds("about-port-repository")
            .expect("separate Rust port repository link");
        let author = cx.debug_bounds("about-port-author").unwrap();
        assert!(repository.top() > author.bottom());
        assert_eq!(repository.size.width, author.size.width);
        assert!(repository.size.height < author.size.height);
        assert_eq!(cx.opened_url(), None);
        cx.simulate_click(repository.center(), Default::default());
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://github.com/scclie/pitchee-desktop-rs")
        );
        assert!(cx.update(|window, cx| more.read(cx).focus[6].is_focused(window)));
    }

    #[gpui::test]
    fn rust_port_author_has_separate_source_style_row_and_explicit_safe_profile_link(
        cx: &mut TestAppContext,
    ) {
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(420.), px(1400.)));
        cx.run_until_parked();
        for id in ["more-settings", "settings-about"] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
        }
        let port = cx
            .debug_bounds("about-port-author")
            .expect("separate Rust port author row");
        let heading = cx.debug_bounds("about-port-heading").unwrap();
        assert!(heading.top() > cx.debug_bounds("about-core").unwrap().bottom());
        assert!(port.top() >= heading.bottom());
        assert_eq!(port.size, size(px(380.), px(76.)));
        assert_eq!(
            cx.debug_bounds("about-portrait-2").unwrap().size,
            size(px(52.), px(52.))
        );
        assert_eq!(cx.opened_url(), None);
        cx.simulate_click(port.center(), Default::default());
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://github.com/scclie")
        );
        assert!(cx.update(|window, cx| more.read(cx).focus[5].is_focused(window)));
        cx.update(|_, cx| cx.open_url("https://github.com/Project-Pitchee/Core"));
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: Keystroke::parse("enter").unwrap(),
        });
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://github.com/Project-Pitchee/Core")
        );
        cx.simulate_keystrokes("enter");
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://github.com/scclie")
        );
        cx.simulate_keystrokes("escape");
        assert!(cx.update(|window, cx| more.read(cx).focus[7].is_focused(window)));
    }

    #[gpui::test]
    fn about_route_renders_linked_source_rows_and_restores_menu_focus(cx: &mut TestAppContext) {
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(420.), px(1200.)));
        cx.run_until_parked();
        for id in ["more-settings", "settings-about"] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
        }
        assert!(
            cx.debug_bounds("about-header").is_some(),
            "linked AboutSection replaces unfinished body"
        );
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/android_about.json")).unwrap();
        let geometry = &fixture["geometry"];
        assert_eq!(
            cx.debug_bounds("about-header").unwrap().top()
                - cx.debug_bounds("more-back").unwrap().bottom(),
            px(geometry["parent_gap"].as_f64().unwrap() as f32)
        );
        assert_eq!(
            cx.debug_bounds("about-logo").unwrap().size,
            size(px(66.), px(66.))
        );
        for id in ["about-portrait-0", "about-portrait-1"] {
            assert_eq!(cx.debug_bounds(id).unwrap().size, size(px(52.), px(52.)));
        }
        for id in ["about-lvy", "about-ryo"] {
            let bounds = cx.debug_bounds(id).unwrap();
            assert_eq!(bounds.size.height, px(76.));
            assert_eq!(bounds.size.width, px(380.));
        }
        cx.simulate_keystrokes("escape");
        assert_eq!(more.read_with(cx, |m, _| m.settings), SettingsPage::Menu);
        assert!(cx.update(|window, cx| more.read(cx).focus[7].is_focused(window)));
    }

    #[gpui::test]
    fn about_links_dispatch_only_explicit_mouse_or_keyboard_on_test_platform(
        cx: &mut TestAppContext,
    ) {
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(420.), px(1200.)));
        cx.run_until_parked();
        for id in ["more-settings", "settings-about"] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
        }
        assert_eq!(cx.opened_url(), None);
        for (id, url) in [
            ("about-lvy", "https://github.com/HaoduyouduDev"),
            ("about-ryo", "https://github.com/RyouDYFZ"),
            (
                "about-repository",
                "https://github.com/project-pitchee/Pitchee-Android",
            ),
            ("about-core", "https://github.com/Project-Pitchee/Core"),
            ("about-port-author", "https://github.com/scclie"),
            (
                "about-port-repository",
                "https://github.com/scclie/pitchee-desktop-rs",
            ),
        ] {
            cx.simulate_keystrokes("down");
            let marker = "https://example.invalid/about-marker";
            cx.update(|_, cx| cx.open_url(marker));
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
            assert_eq!(cx.opened_url().as_deref(), Some(url));
            assert_eq!(
                more.read_with(cx, |m, _| (m.page, m.settings)),
                (MorePage::Settings, SettingsPage::About)
            );
            for key in ["enter", "space"] {
                cx.update(|_, cx| cx.open_url(marker));
                cx.simulate_event(KeyDownEvent {
                    keystroke: Keystroke::parse(key).unwrap(),
                    is_held: false,
                });
                assert_eq!(cx.opened_url().as_deref(), Some(url));
                // a different test-platform marker makes a duplicate keyup dispatch observable
                cx.update(|_, cx| cx.open_url(marker));
                cx.simulate_event(gpui::KeyUpEvent {
                    keystroke: Keystroke::parse(key).unwrap(),
                });
                cx.simulate_event(KeyDownEvent {
                    keystroke: Keystroke::parse(key).unwrap(),
                    is_held: true,
                });
                assert_eq!(cx.opened_url().as_deref(), Some(marker));
            }
        }
        cx.simulate_keystrokes("alt-left");
        assert!(cx.update(|window, cx| more.read(cx).focus[7].is_focused(window)));
    }

    #[gpui::test]
    fn about_entry_resize_palette_render_and_narrow_reveal_do_not_open_urls(
        cx: &mut TestAppContext,
    ) {
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(320.), px(400.)));
        cx.update(|window, cx| {
            more.update(cx, |m, cx| {
                m.route(MorePage::Settings, SettingsPage::About, 0, window, cx);
            })
        });
        cx.run_until_parked();
        for (palette, _, _) in PALETTES {
            cx.update(|_, cx| {
                more.update(cx, |m, cx| {
                    m.palette = palette;
                    cx.notify();
                })
            });
            for width in [320., 599., 600., 1200.] {
                cx.simulate_resize(size(px(width), px(400.)));
                cx.run_until_parked();
                assert_eq!(cx.opened_url(), None);
            }
        }
        cx.simulate_resize(size(px(320.), px(400.)));
        for id in [
            "about-lvy",
            "about-ryo",
            "about-repository",
            "about-core",
            "about-port-author",
            "about-port-repository",
        ] {
            cx.simulate_keystrokes("tab");
            let bounds = cx.debug_bounds(id).unwrap();
            assert!(
                bounds.top() >= px(0.) && bounds.bottom() <= px(400.),
                "{id}: {bounds:?}"
            );
            assert!(
                bounds.left() >= px(0.) && bounds.right() <= px(320.),
                "{id}: {bounds:?}"
            );
        }
        for width in [1200., 599., 600., 320.] {
            cx.simulate_resize(size(px(width), px(300.)));
            cx.refresh().unwrap();
            cx.run_until_parked();
            let bounds = cx.debug_bounds("about-port-repository").unwrap();
            assert!(
                bounds.top() >= px(0.) && bounds.bottom() <= px(300.),
                "resize must retain visible focused port repository link: {bounds:?}"
            );
            assert!(cx.update(|window, cx| more.read(cx).focus[6].is_focused(window)));
        }
        cx.simulate_resize(size(px(320.), px(400.)));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        let bounds = cx.debug_bounds("settings-about").unwrap();
        assert!(
            bounds.top() >= px(0.) && bounds.bottom() <= px(400.),
            "restored about menu row: {bounds:?}, {:?}",
            more.read_with(cx, |m, _| (
                m.settings,
                m.scroll.offset(),
                m.scroll.bounds_for_item(14)
            ))
        );
        assert_eq!(cx.opened_url(), None);
    }

    #[gpui::test]
    fn source_theme_rows_have_full_width_light_seed_geometry(cx: &mut TestAppContext) {
        let (_more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(420.), px(1000.)));
        cx.run_until_parked();
        for id in ["more-settings", "settings-theme"] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
        }
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/android_theme_selector.json"
        ))
        .unwrap();
        let mut bottom = cx.debug_bounds("more-back").unwrap().bottom() + px(14.);
        for (id, row) in [
            "theme-coral",
            "theme-rose",
            "theme-ocean",
            "theme-forest",
            "theme-indigo",
            "theme-amber",
        ]
        .into_iter()
        .zip(fixture["rows"].as_array().unwrap())
        {
            assert_eq!(id.strip_prefix("theme-").unwrap(), row[0].as_str().unwrap());
            let bounds = cx.debug_bounds(id).expect("source palette row");
            assert_eq!(bounds.top() - bottom, px(10.));
            assert_eq!(bounds.size.height, px(58.));
            assert_eq!(bounds.size.width, px(380.));
            bottom = bounds.bottom();
        }
        let first = cx.debug_bounds("ocean-swatch-0").unwrap();
        let second = cx.debug_bounds("ocean-swatch-1").unwrap();
        let third = cx.debug_bounds("ocean-swatch-2").unwrap();
        assert_eq!(first.size, size(px(26.), px(26.)));
        assert_eq!(second.left() - first.right(), px(6.));
        assert_eq!(third.left() - second.right(), px(6.));
    }

    #[gpui::test]
    fn narrow_palette_failure_reveals_retry_but_late_failure_keeps_new_route_scroll(
        cx: &mut TestAppContext,
    ) {
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(320.), px(400.)));
        cx.update(|window, cx| {
            more.update(cx, |m, cx| {
                m.route(MorePage::Settings, SettingsPage::Theme, 0, window, cx)
            })
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("down down down enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: Keystroke::parse("enter").unwrap(),
        });
        assert_eq!(more.read_with(cx, |m, _| m.settings), SettingsPage::Theme);
        cx.update(|_, cx| {
            more.update(cx, |m, cx| {
                m.palette_saved(Palette::Coral, None, Some("injected failure".into()), cx)
            })
        });
        cx.run_until_parked();
        let error = cx.debug_bounds("theme-error").unwrap();
        assert!(
            error.top() >= px(0.) && error.bottom() <= px(400.),
            "{error:?}"
        );
        assert!(cx.update(|window, cx| more.read(cx).focus[3].is_focused(window)));
        cx.simulate_keystrokes("enter escape");
        let before = more.read_with(cx, |m, _| m.scroll.offset());
        cx.update(|_, cx| {
            more.update(cx, |m, cx| {
                m.palette_saved(Palette::Coral, None, Some("late failure".into()), cx)
            })
        });
        cx.run_until_parked();
        assert_eq!(more.read_with(cx, |m, _| m.scroll.offset()), before);
        assert!(cx.update(|window, cx| more.read(cx).focus[2].is_focused(window)));
    }

    #[gpui::test]
    fn every_palette_keyboard_path_emits_once_and_confirmed_reselection_is_noop(
        cx: &mut TestAppContext,
    ) {
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(420.), px(1000.)));
        cx.update(|window, cx| {
            more.update(cx, |m, cx| {
                m.route(MorePage::Settings, SettingsPage::Theme, 0, window, cx)
            })
        });
        let requests = Rc::new(RefCell::new(Vec::new()));
        let received = requests.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&more, move |_, event: &PaletteRequested, _| {
                received.borrow_mut().push(event.0)
            })
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("down enter space");
        assert!(requests.borrow().is_empty());
        for (index, palette) in [
            Palette::Rose,
            Palette::Ocean,
            Palette::Forest,
            Palette::Indigo,
            Palette::Amber,
            Palette::Coral,
        ]
        .into_iter()
        .enumerate()
        {
            if palette == Palette::Coral {
                cx.simulate_keystrokes("up up up up up");
            } else {
                cx.simulate_keystrokes("down");
            }
            cx.simulate_keystrokes("enter enter space");
            assert_eq!(requests.borrow().len(), index + 1);
            assert_eq!(requests.borrow().last(), Some(&palette));
            assert_ne!(more.read_with(cx, |m, _| m.palette), palette);
            cx.update(|_, cx| more.update(cx, |m, cx| m.palette_saved(palette, None, None, cx)));
            cx.simulate_keystrokes("enter space");
            assert_eq!(requests.borrow().len(), index + 1);
        }
    }

    #[gpui::test]
    fn narrow_goal_failure_is_visible_without_changing_retry_focus(cx: &mut TestAppContext) {
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(320.), px(400.)));
        cx.update(|window, cx| {
            more.update(cx, |m, cx| {
                m.route(MorePage::Settings, SettingsPage::VoiceGoal, 0, window, cx)
            })
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("down down enter");
        cx.update(|_, cx| {
            more.update(cx, |m, cx| {
                m.saved(
                    VoicePreference::Feminine,
                    None,
                    Some("injected failure".into()),
                    cx,
                )
            })
        });
        cx.run_until_parked();
        let error = cx.debug_bounds("goal-error").unwrap();
        assert!(
            error.top() >= px(0.) && error.bottom() <= px(400.),
            "save failure must be visible: {error:?}"
        );
        assert!(cx.update(|window, cx| more.read(cx).focus[2].is_focused(window)));
        cx.simulate_keystrokes("enter escape");
        let before = more.read_with(cx, |m, _| m.scroll.offset());
        cx.update(|_, cx| {
            more.update(cx, |m, cx| {
                m.saved(
                    VoicePreference::Feminine,
                    None,
                    Some("late failure".into()),
                    cx,
                )
            })
        });
        cx.run_until_parked();
        assert_eq!(more.read_with(cx, |m, _| m.settings), SettingsPage::Menu);
        assert_eq!(more.read_with(cx, |m, _| m.scroll.offset()), before);
        assert!(cx.update(|window, cx| more.read(cx).focus[3].is_focused(window)));
    }

    #[gpui::test]
    fn native_enter_keyup_must_not_click_the_newly_focused_back_button(cx: &mut TestAppContext) {
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(420.), px(1000.)));
        cx.run_until_parked();
        let link = cx.debug_bounds("more-settings").unwrap();
        cx.simulate_click(link.center(), Default::default());
        cx.simulate_keystrokes("down down down enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: Keystroke::parse("enter").unwrap(),
        });
        assert_eq!(
            more.read_with(cx, |m, _| m.settings),
            SettingsPage::VoiceGoal
        );
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: Keystroke::parse("space").unwrap(),
        });
        assert_eq!(
            more.read_with(cx, |m, _| m.settings),
            SettingsPage::VoiceGoal
        );
    }

    #[gpui::test]
    fn goal_pointer_and_keyboard_emit_once_pending_back_and_completion_keep_focus(
        cx: &mut TestAppContext,
    ) {
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(420.), px(900.)));
        cx.run_until_parked();
        let requests = Rc::new(RefCell::new(Vec::new()));
        let received = requests.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&more, move |_, event: &PreferenceRequested, _| {
                received.borrow_mut().push(event.0)
            })
        });
        for id in ["more-settings", "settings-voice-goal", "goal-masculine"] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
            cx.run_until_parked();
        }
        assert_eq!(*requests.borrow(), [VoicePreference::Masculine]);
        assert_eq!(
            more.read_with(cx, |m, _| (m.goal, m.pending)),
            (VoicePreference::Feminine, Some(VoicePreference::Masculine))
        );
        cx.simulate_keystrokes("enter space");
        cx.simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse("enter").unwrap(),
            is_held: true,
        });
        let bounds = cx.debug_bounds("goal-feminine").unwrap();
        cx.simulate_click(bounds.center(), Default::default());
        assert_eq!(*requests.borrow(), [VoicePreference::Masculine]);
        cx.simulate_keystrokes("escape");
        cx.update(|_, cx| {
            more.update(cx, |m, cx| {
                m.saved(VoicePreference::Masculine, None, None, cx)
            })
        });
        cx.run_until_parked();
        assert_eq!(
            more.read_with(cx, |m, _| (m.page, m.settings)),
            (MorePage::Settings, SettingsPage::Menu)
        );
        assert!(cx.update(|window, cx| more.read(cx).focus[3].is_focused(window)));
        cx.simulate_keystrokes("enter tab enter");
        cx.run_until_parked();
        assert_eq!(
            *requests.borrow(),
            [VoicePreference::Masculine, VoicePreference::Feminine]
        );
    }

    #[gpui::test]
    fn every_unported_child_returns_to_its_own_menu_with_focus(cx: &mut TestAppContext) {
        let (more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(420.), px(1000.)));
        cx.run_until_parked();
        for (index, id, page) in [
            (1, "more-spectrum", MorePage::Spectrum),
            (2, "more-library", MorePage::KnowledgeBase),
            (3, "more-piano", MorePage::Piano),
            (4, "more-health", MorePage::VoiceHealth),
        ] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
            cx.run_until_parked();
            assert_eq!(more.read_with(cx, |m, _| m.page), page);
            cx.simulate_keystrokes("escape");
            assert_eq!(more.read_with(cx, |m, _| m.page), MorePage::Menu);
            assert!(cx.update(|window, cx| more.read(cx).focus[index].is_focused(window)));
        }
        let bounds = cx.debug_bounds("more-settings").unwrap();
        cx.simulate_click(bounds.center(), Default::default());
        cx.run_until_parked();
        for (i, (page, id, _, _)) in MENU.into_iter().enumerate() {
            if page == SettingsPage::VoiceGoal {
                continue;
            }
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
            cx.run_until_parked();
            assert_eq!(more.read_with(cx, |m, _| m.settings), page);
            cx.simulate_keystrokes("alt-left");
            assert_eq!(more.read_with(cx, |m, _| m.settings), SettingsPage::Menu);
            assert!(cx.update(|window, cx| more.read(cx).focus[i + 1].is_focused(window)));
            cx.run_until_parked();
        }
    }

    #[gpui::test]
    fn fixture_dimensions_reach_actual_more_settings_and_goal_layout(cx: &mut TestAppContext) {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/android_more_settings.json"
        ))
        .unwrap();
        for ((title, glyph, _), source) in MENU_ITEMS
            .iter()
            .zip(fixture["more_menu"].as_array().unwrap())
        {
            assert_eq!(*title, source[0].as_str().unwrap());
            assert_eq!(
                glyph.path(),
                format!("icons/{}.svg", source[1].as_str().unwrap())
            );
        }
        let (_more, cx) =
            cx.add_window_view(|_, cx| More::new(VoicePreference::Feminine, None, None, cx));
        cx.simulate_resize(size(px(420.), px(1000.)));
        cx.run_until_parked();
        let spectrum = cx.debug_bounds("more-spectrum").unwrap();
        let library = cx.debug_bounds("more-library").unwrap();
        let piano = cx.debug_bounds("more-piano").unwrap();
        let health = cx.debug_bounds("more-health").unwrap();
        assert_eq!(
            spectrum.left(),
            px(fixture["layout"]["padding"][0].as_f64().unwrap() as f32)
        );
        assert_eq!(spectrum.size.height, px(204.));
        assert_eq!(library.top() - spectrum.bottom(), px(12.));
        assert_eq!(piano.top() - library.bottom(), px(18.));
        assert_eq!(piano.size.height, px(224.));
        assert_eq!(piano.top(), health.top());
        assert_eq!(health.left() - piano.right(), px(12.));
        let link = cx.debug_bounds("more-settings").unwrap();
        assert_eq!(link.size.height, px(72.));
        cx.simulate_click(link.center(), Default::default());
        cx.run_until_parked();
        let mut previous = None;
        for (_, id, _, _) in MENU {
            let row = cx.debug_bounds(id).unwrap();
            assert_eq!(row.size.height, px(76.));
            if let Some(bottom) = previous {
                assert_eq!(row.top() - bottom, px(10.));
            }
            previous = Some(row.bottom());
        }
        let bounds = cx.debug_bounds("settings-voice-goal").unwrap();
        cx.simulate_click(bounds.center(), Default::default());
        cx.run_until_parked();
        let feminine = cx.debug_bounds("goal-feminine").unwrap();
        let masculine = cx.debug_bounds("goal-masculine").unwrap();
        assert_eq!(feminine.size.height, px(176.));
        assert_eq!(masculine.top() - feminine.bottom(), px(12.));
        assert_eq!(
            feminine.top() - cx.debug_bounds("more-back").unwrap().bottom(),
            px(24.)
        );
    }
}
