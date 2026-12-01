use gpui::{
    App, AppContext, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use pitchee_desktop_rs::{assets::EmbeddedAssets, navigation::Destination, ui::shell::Shell};

fn main() {
    Application::new()
        .with_assets(EmbeddedAssets)
        .run(|cx: &mut App| {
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
                    // the 0.2.2 wayland backend ignores the initial TitlebarOptions
                    // title, so the native toplevel needs it set separately
                    window.set_window_title("Pitchee Desktop");
                    cx.new(|cx| Shell::new(Destination::default(), window, cx))
                },
            )
            .expect("failed to open the Pitchee Desktop window");
            cx.activate(true);
        });
}
