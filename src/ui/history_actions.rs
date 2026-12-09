use super::{dashboard::Page, history::History};
use crate::{
    assets::Icon,
    design::theme::{ThemeRole, ThemeScheme},
    history::{HistoryEntry, format_timestamp},
};
use gpui::{
    Context, Div, FocusHandle, FontWeight, KeyDownEvent, Window, div, prelude::*, px, rgba, svg,
};
use std::collections::BTreeMap;

#[derive(Clone)]
enum Mutation {
    Pin { id: String, pinned: bool },
    Delete { id: String },
}

impl History {
    pub(super) fn replace_entries(
        &mut self,
        mut entries: Vec<HistoryEntry>,
        cx: &mut Context<Self>,
    ) {
        let mut old = BTreeMap::new();
        for (index, entry) in self.entries.iter().enumerate() {
            if let (Some(row), Some(actions)) =
                (self.focus.get(index + 1), self.action_focus.get(index))
            {
                old.insert(entry.id.clone(), (row.clone(), actions.clone()));
            }
        }
        entries.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.timestamp_ms.cmp(&a.timestamp_ms))
                .then_with(|| a.id.cmp(&b.id))
        });
        self.entries = entries.into_iter().take(100).collect();
        let root = self.focus[0].clone();
        self.focus = vec![root];
        self.action_focus.clear();
        for entry in &self.entries {
            let (row, actions) = old.remove(&entry.id).unwrap_or_else(|| {
                (
                    cx.focus_handle(),
                    std::array::from_fn(|_| cx.focus_handle()),
                )
            });
            self.focus.push(row);
            self.action_focus.push(actions);
        }
    }

    pub(super) fn request_delete(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.mutation_busy || self.loading || self.pending_delete.is_some() {
            return;
        }
        self.pending_delete = self.entries.iter().find(|entry| entry.id == id).cloned();
        self.error = None;
        if self.pending_delete.is_some() {
            self.confirm_focus[0].focus(window);
        }
        cx.notify();
    }

    pub(super) fn cancel_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mutation_busy {
            return;
        }
        if let Some(entry) = self.pending_delete.take()
            && let Some(index) = self
                .entries
                .iter()
                .position(|current| current.id == entry.id)
        {
            self.action_focus[index][1].focus(window);
        }
        cx.notify();
    }

    pub(super) fn confirm_delete(
        &mut self,
        expected_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = &self.pending_delete else {
            return;
        };
        if entry.id != expected_id {
            return;
        }
        let mutation = Mutation::Delete {
            id: entry.id.clone(),
        };
        self.confirm_focus[1].focus(window);
        self.mutate_record(mutation, self.confirm_focus[1].clone(), window, cx);
    }

    pub(super) fn toggle_pin(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_delete.is_some() {
            return;
        }
        let Some(index) = self.entries.iter().position(|entry| entry.id == id) else {
            return;
        };
        let mutation = Mutation::Pin {
            id: id.into(),
            pinned: !self.entries[index].pinned,
        };
        self.action_focus[index][0].focus(window);
        self.mutate_record(mutation, self.action_focus[index][0].clone(), window, cx);
    }

    fn mutate_record(
        &mut self,
        mutation: Mutation,
        origin: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mutation_busy || self.loading {
            return;
        }
        let Some(Ok(store)) = self.store.clone() else {
            self.error = Some("History store is unavailable".into());
            cx.notify();
            return;
        };
        self.mutation_busy = true;
        self.error = None;
        if matches!(mutation, Mutation::Delete { .. }) {
            self.stop(cx);
        }
        let operation = mutation.clone();
        let work = cx.background_executor().spawn(async move {
            match operation {
                Mutation::Pin { id, pinned } => store.set_pinned(&id, pinned),
                Mutation::Delete { id } => store.delete(&id),
            }
            .map_err(|error| error.to_string())
        });
        self.mutation_task = Some(cx.spawn_in(window, async move |view, cx| {
            let result = work.await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.mutation_busy = false;
                match result {
                    Ok(()) => {
                        let mut entries = view.entries.clone();
                        match &mutation {
                            Mutation::Pin { id, pinned } => { if let Some(entry) = entries.iter_mut().find(|entry| entry.id == *id) { entry.pinned = *pinned; } }
                            Mutation::Delete { id } => { entries.retain(|entry| entry.id != *id); view.pending_delete = None; view.detail = None; }
                        }
                        view.replace_entries(entries, cx);
                        if origin.is_focused(window) && window.is_window_active() {
                            match &mutation {
                                Mutation::Pin { id, .. } => { if let Some(index) = view.entries.iter().position(|entry| entry.id == *id) { view.action_focus[index][0].focus(window); } }
                                Mutation::Delete { .. } => match view.page { Page::History => view.focus[0].focus(window), Page::Activity => view.activity_focus[0].focus(window), _ => view.dashboard_focus[9].focus(window) },
                            }
                        }
                        view.refresh(cx);
                    }
                    Err(error) => {
                        view.error = Some(match mutation { Mutation::Delete { .. } => format!("Deletion could not finish: {error}. Retry to finish removing the saved audio."), Mutation::Pin { .. } => format!("Could not change pin: {error}") });
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn history_actions(
        &self,
        entry: &HistoryEntry,
        scheme: &ThemeScheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(index) = self
            .entries
            .iter()
            .position(|current| current.id == entry.id)
        else {
            return div();
        };
        let mut row = div().flex().flex_none().items_center().gap(px(4.));
        for (action, icon, label) in [
            (0, Icon::Pin, if entry.pinned { "Unpin" } else { "Pin" }),
            (1, Icon::Delete, "Delete"),
        ] {
            let click_id = entry.id.clone();
            let key_id = click_id.clone();
            let color = rgba(
                scheme
                    .color(if action == 1 {
                        ThemeRole::Error
                    } else {
                        ThemeRole::Primary
                    })
                    .to_rgba(),
            );
            row = row.child(
                div()
                    .id(gpui::SharedString::from(format!(
                        "record-action-{}-{action}",
                        entry.id
                    )))
                    .debug_selector(move || format!("record-action-{index}-{action}"))
                    .track_focus(&self.action_focus[index][action])
                    .flex_none()
                    .px(px(6.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .text_color(color)
                    .opacity(if self.mutation_busy || self.loading {
                        0.38
                    } else {
                        1.
                    })
                    .when(
                        self.action_focus[index][action].is_focused(window),
                        |view| view.border_2().border_color(color),
                    )
                    .when(action == 0 && entry.pinned, |view| {
                        view.bg(rgba(scheme.color(ThemeRole::PrimaryContainer).to_rgba()))
                    })
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(svg().path(icon.path()).size(px(18.)).text_color(color))
                    .child(div().text_size(px(11.)).child(label))
                    .on_click(cx.listener(move |view, event, window, cx| {
                        cx.stop_propagation();
                        if matches!(event, gpui::ClickEvent::Mouse(_)) {
                            if action == 0 {
                                view.toggle_pin(&click_id, window, cx);
                            } else {
                                view.request_delete(&click_id, window, cx);
                            }
                        }
                    }))
                    .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                        match event.keystroke.key.as_str() {
                            "enter" | "space" if !event.is_held => {
                                if action == 0 {
                                    view.toggle_pin(&key_id, window, cx);
                                } else {
                                    view.request_delete(&key_id, window, cx);
                                }
                            }
                            "tab" => {
                                if event.keystroke.modifiers.shift {
                                    window.focus_prev();
                                } else {
                                    window.focus_next();
                                }
                            }
                            _ => return,
                        }
                        cx.notify();
                        cx.stop_propagation();
                    })),
            );
        }
        row
    }

    pub(super) fn delete_confirmation(
        &self,
        scheme: &ThemeScheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let entry = self.pending_delete.as_ref().unwrap();
        let color = |role| rgba(scheme.color(role).to_rgba());
        let mut dialog = div()
            .w_full()
            .max_w(px(440.))
            .rounded(px(24.))
            .p(px(24.))
            .bg(color(ThemeRole::SurfaceContainerHigh))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .text_size(px(24.))
                    .font_weight(FontWeight::BOLD)
                    .child("Delete this record"),
            )
            .child(format_timestamp(entry.timestamp_ms))
            .child(format!(
                "{:.1} · Delete this record and its saved audio?",
                entry.score
            ));
        if let Some(error) = &self.error {
            dialog = dialog.child(
                div()
                    .text_color(color(ThemeRole::Error))
                    .child(error.clone()),
            );
        }
        if self.mutation_busy {
            dialog = dialog.child("Deleting…");
        }
        let mut buttons = div().flex().justify_end().gap(px(12.));
        for (index, label) in [(0, "Cancel"), (1, "Delete")] {
            let click_id = entry.id.clone();
            let key_id = click_id.clone();
            buttons = buttons.child(
                div()
                    .id(("delete-confirm", index))
                    .debug_selector(move || format!("delete-confirm-{index}"))
                    .track_focus(&self.confirm_focus[index])
                    .cursor_pointer()
                    .p(px(12.))
                    .rounded(px(12.))
                    .text_color(color(if index == 1 {
                        ThemeRole::Error
                    } else {
                        ThemeRole::Primary
                    }))
                    .opacity(if self.mutation_busy { 0.38 } else { 1. })
                    .when(self.confirm_focus[index].is_focused(window), |view| {
                        view.border_2().border_color(color(ThemeRole::Primary))
                    })
                    .child(label)
                    .on_click(cx.listener(move |view, event, window, cx| {
                        cx.stop_propagation();
                        if !view.mutation_busy && matches!(event, gpui::ClickEvent::Mouse(_)) {
                            if index == 0 {
                                view.cancel_delete(window, cx);
                            } else {
                                view.confirm_delete(&click_id, window, cx);
                            }
                        }
                    }))
                    .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                        match event.keystroke.key.as_str() {
                            "tab" => view.confirm_focus[1 - index].focus(window),
                            "escape" if !event.is_held => view.cancel_delete(window, cx),
                            "enter" | "space" if !event.is_held && !view.mutation_busy => {
                                if index == 0 {
                                    view.cancel_delete(window, cx);
                                } else {
                                    view.confirm_delete(&key_id, window, cx);
                                }
                            }
                            _ => return,
                        }
                        cx.notify();
                        cx.stop_propagation();
                    })),
            );
        }
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p(px(20.))
            .child(dialog.child(buttons))
    }
}
