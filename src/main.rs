#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gpui_kit::platform::application;
use gpui_kit::{App, AppContext, Bounds, WindowBounds, WindowOptions, px, size};
use knox_launcher::ui::KnoxApp;

fn main() {
    if knox_launcher::update::run_helper() {
        return;
    }
    application().run(|cx: &mut App| {
        knox_launcher::ui::init_kit(cx);
        let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
        let window = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(1024.), px(720.))),
                app_id: Some("knox-launcher".to_owned()),
                titlebar: Some(gpui_kit::TitlebarOptions {
                    title: Some("Knox Launcher".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            cx,
            |_, cx| cx.new(|_| KnoxApp::new()),
        );
        if let Err(error) = window {
            eprintln!("cannot open window: {error:#}");
            return;
        }
        cx.activate(true);
    });
}
