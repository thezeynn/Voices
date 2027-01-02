mod api;
mod app;
mod screens;
mod state;
mod voice_bridge;
mod ws;

use leptos::prelude::*;

fn main() {
    let is_overlay = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .map(|s| s.contains("overlay=1"))
        .unwrap_or(false);
    if is_overlay {
        mount_to_body(app::VoiceOverlayApp);
    } else {
        mount_to_body(app::App);
    }
}
