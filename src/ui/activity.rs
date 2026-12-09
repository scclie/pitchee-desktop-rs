use super::{dashboard::Page, history::History};
use crate::{
    calendar::{LocalDate, MONTHS, local_date, month_cells, shift_month},
    dashboard::Activity,
    design::{
        colors::{INFO, WARNING},
        theme::{ThemeRole, ThemeScheme},
    },
    history::format_timestamp,
};
use gpui::{Context, Div, FontWeight, KeyDownEvent, Window, div, prelude::*, px, rgba};
use std::io;

pub(super) fn today() -> io::Result<LocalDate> {
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(io::Error::other)?;
    local_date(u64::try_from(time.as_millis()).map_err(io::Error::other)?)
}

#[derive(Clone, Copy)]
pub(super) enum Action {
    Back,
    All,
    Month(i32),
    Day(LocalDate),
}

impl History {
    pub(super) fn activity_action(
        &mut self,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            Action::Back => {
                self.route_dashboard(Page::Overview, window, cx);
                return;
            }
            Action::All => {
                self.route_dashboard(Page::History, window, cx);
                return;
            }
            _ => {}
        }
        let result = (|| {
            let today = today()?;
            match action {
                Action::Day(day) if day.valid() && day <= today => {
                    self.activity_day = Some(day);
                    self.activity_focus[usize::from(day.day) + 3].focus(window);
                }
                Action::Month(delta) if delta == -1 || delta == 1 => {
                    let Some(month) = self.activity_month else {
                        return Ok(());
                    };
                    let data = Activity::build(&self.entries, &self.opened_days, today)?;
                    if (delta < 0 && month <= data.earliest_month)
                        || (delta > 0 && month >= today.month_start())
                    {
                        return Ok(());
                    }
                    let next = shift_month(month, delta)?;
                    self.activity_month = Some(next);
                    let focus = if delta < 0 && next > data.earliest_month {
                        2
                    } else if delta > 0 && next < today.month_start() {
                        3
                    } else {
                        0
                    };
                    self.activity_focus[focus].focus(window);
                }
                _ => {}
            }
            Ok::<_, io::Error>(())
        })();
        if let Err(error) = result {
            self.error = Some(error.to_string());
        }
        cx.notify();
    }

    fn activity_control(
        &self,
        card: Div,
        index: usize,
        action: Action,
        enabled: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        card.id(("activity-control", index))
            .debug_selector(move || format!("activity-control-{index}"))
            .opacity(if enabled { 1. } else { 0.25 })
            .when(enabled, |view| {
                view.track_focus(&self.activity_focus[index])
                    .cursor_pointer()
            })
            .when(
                enabled && self.activity_focus[index].is_focused(window),
                |view| view.border_2(),
            )
            .on_click(cx.listener(move |view, event, window, cx| {
                if enabled && matches!(event, gpui::ClickEvent::Mouse(_)) {
                    view.activity_action(action, window, cx);
                }
            }))
            .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "enter" | "space" if enabled && !event.is_held => {
                        view.activity_action(action, window, cx)
                    }
                    "escape" if !event.is_held => view.activity_action(Action::Back, window, cx),
                    "tab" => {
                        if event.keystroke.modifiers.shift {
                            window.focus_prev();
                        } else {
                            window.focus_next();
                        }
                    }
                    _ => return,
                }
                if let Some(index) = view
                    .activity_focus
                    .iter()
                    .position(|focus| focus.is_focused(window))
                {
                    view.scroll
                        .scroll_to_item(if index < 2 { index * 2 } else { 3 });
                }
                cx.notify();
                cx.stop_propagation();
            }))
    }

    pub(super) fn activity_content(
        &self,
        scheme: &ThemeScheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let color = |role| rgba(scheme.color(role).to_rgba());
        let mut body = div()
            .id("activity-page")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(20.))
            .py(px(24.))
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(
                self.activity_control(
                    div()
                        .text_color(color(ThemeRole::Primary))
                        .child("← Dashboard"),
                    0,
                    Action::Back,
                    true,
                    window,
                    cx,
                ),
            )
            .child(
                div()
                    .text_size(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .child("Activity"),
            )
            .child(
                self.activity_control(
                    div()
                        .w_full()
                        .rounded(px(16.))
                        .bg(color(ThemeRole::SurfaceContainerLow))
                        .p(px(18.))
                        .child("View all records →"),
                    1,
                    Action::All,
                    true,
                    window,
                    cx,
                ),
            );
        let data = today().and_then(|today| {
            Activity::build(&self.entries, &self.opened_days, today).map(|data| (today, data))
        });
        let (today, data) = match data {
            Ok(data) => data,
            Err(error) => return body.child(error.to_string()),
        };
        let (Some(month), Some(selected)) = (self.activity_month, self.activity_day) else {
            return body.child("Calendar is unavailable");
        };
        let cells = match month_cells(month, 0) {
            Ok(cells) => cells,
            Err(error) => return body.child(error.to_string()),
        };
        let mut calendar = div()
            .w_full()
            .flex_none()
            .rounded(px(16.))
            .p(px(18.))
            .bg(color(ThemeRole::SurfaceContainerLow))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_1().font_weight(FontWeight::BOLD).child(format!(
                        "{} {}",
                        month.year,
                        MONTHS[usize::from(month.month - 1)]
                    )))
                    .child(
                        self.activity_control(
                            div()
                                .size(px(44.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child("‹"),
                            2,
                            Action::Month(-1),
                            month > data.earliest_month,
                            window,
                            cx,
                        ),
                    )
                    .child(
                        self.activity_control(
                            div()
                                .size(px(44.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child("›"),
                            3,
                            Action::Month(1),
                            month < today.month_start(),
                            window,
                            cx,
                        ),
                    ),
            );
        let mut weekdays = div().flex().w_full().gap(px(4.));
        for day in ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"] {
            weekdays = weekdays.child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_center()
                    .text_size(px(11.))
                    .child(day),
            );
        }
        calendar = calendar.child(weekdays).child(div().h(px(8.)));
        for week in cells.chunks(7) {
            let mut row = div().flex().w_full().gap(px(4.)).mb(px(4.));
            for day in week {
                let Some(day) = day else {
                    row = row.child(div().flex_1().h(px(48.)));
                    continue;
                };
                let opened = data.opened.contains(day);
                let recorded = data.recorded.contains(day);
                let mut cell = div()
                    .flex_1()
                    .min_w(px(0.))
                    .h(px(48.))
                    .rounded(px(12.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(4.))
                    .text_size(px(14.))
                    .font_weight(if *day == selected {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .child(day.day.to_string());
                if *day == selected {
                    cell = cell.bg(color(ThemeRole::PrimaryContainer));
                } else if opened {
                    cell = cell.bg(super::source_card::with_alpha(
                        rgba(WARNING.to_rgba()),
                        0.14,
                    ));
                }
                let dot = div().size(px(6.)).rounded_full();
                cell = cell.child(if recorded {
                    dot.bg(rgba(INFO.to_rgba()))
                } else if opened {
                    dot.bg(rgba(WARNING.to_rgba()))
                } else {
                    dot
                });
                row = row.child(self.activity_control(
                    cell,
                    usize::from(day.day) + 3,
                    Action::Day(*day),
                    *day <= today,
                    window,
                    cx,
                ));
            }
            calendar = calendar.child(row);
        }
        calendar = calendar.child(
            div()
                .flex()
                .gap(px(18.))
                .mt(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .size(px(7.))
                                .rounded_full()
                                .bg(rgba(WARNING.to_rgba())),
                        )
                        .child("Opened"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(div().size(px(7.)).rounded_full().bg(rgba(INFO.to_rgba())))
                        .child("Assessed"),
                ),
        );
        body = body.child(calendar).child(
            div()
                .text_size(px(16.))
                .font_weight(FontWeight::BOLD)
                .child(selected.label()),
        );
        if let Some(error) = &self.error {
            body = body.child(
                div()
                    .text_color(color(ThemeRole::Error))
                    .child(error.clone()),
            );
        }
        if !self.warnings.is_empty() {
            body = body.child(
                div()
                    .text_color(color(ThemeRole::Error))
                    .child(self.warnings.join("; ")),
            );
        }
        let indices = data.selected(selected);
        if indices.is_empty() {
            body = body.child("No assessments on this day.");
        }
        let row_ids = std::rc::Rc::new(indices.to_vec());
        let notices = usize::from(self.error.is_some()) + usize::from(!self.warnings.is_empty());
        for index in indices {
            let index = *index;
            let entry = &self.entries[index];
            let row_ids = row_ids.clone();
            body = body.child(
                div()
                    .id(("activity-record", index))
                    .track_focus(&self.focus[index + 1])
                    .cursor_pointer()
                    .flex_none()
                    .rounded(px(16.))
                    .p(px(16.))
                    .bg(color(ThemeRole::SurfaceContainerLow))
                    .child(format_timestamp(entry.timestamp_ms))
                    .child(format!(
                        "{:.1} · S {:.1}   N {:.1}",
                        entry.score, entry.timbre, entry.naturalness
                    ))
                    .child(self.history_actions(entry, scheme, window, cx))
                    .when(entry.pinned, |view| {
                        view.child(
                            div()
                                .text_size(px(11.))
                                .text_color(color(ThemeRole::Primary))
                                .child("Pinned"),
                        )
                    })
                    .on_click(cx.listener(move |view, event, window, cx| {
                        if matches!(event, gpui::ClickEvent::Mouse(_)) {
                            view.open(index, window, cx);
                        }
                    }))
                    .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                        match event.keystroke.key.as_str() {
                            "enter" | "space" if !event.is_held => view.open(index, window, cx),
                            "escape" => view.activity_action(Action::Back, window, cx),
                            "tab" => {
                                if event.keystroke.modifiers.shift {
                                    window.focus_prev();
                                } else {
                                    window.focus_next();
                                }
                            }
                            _ => return,
                        }
                        if let Some(position) = row_ids
                            .iter()
                            .position(|index| view.focus[*index + 1].is_focused(window))
                        {
                            view.scroll.scroll_to_item(5 + notices + position);
                        }
                        cx.notify();
                        cx.stop_propagation();
                    })),
            );
        }
        body
    }
}
