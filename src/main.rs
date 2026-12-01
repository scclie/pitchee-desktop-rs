use gpui::{
    App, Application, Bounds, Context, IntoElement, Render, TitlebarOptions, Window, WindowBounds,
    WindowOptions, div, prelude::*, px, rgb, size,
};

struct PitcheeDesktop;

impl Render for PitcheeDesktop {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .size_full()
            .justify_center()
            .items_center()
            .gap_3()
            .bg(rgb(0x20242b))
            .text_color(rgb(0xf1f3f5))
            .text_xl()
            .child("Pitchee Desktop — MVP foundation")
            .child("Score profile: feminization")
    }
}

fn main() {
    // the published GPUI 0.2.2 uses this API, not the gpui_platform API on Zed main.
    Application::new().run(|cx: &mut App| {
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(640.0), px(360.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Pitchee Desktop".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |window, cx| {
                // the 0.2.2 Wayland backend ignores the initial TitlebarOptions
                // title, so the native toplevel needs it set separately.
                window.set_window_title("Pitchee Desktop");
                cx.new(|_| PitcheeDesktop)
            },
        )
        .expect("failed to open the Pitchee Desktop window");
        cx.activate(true);
    });
}
