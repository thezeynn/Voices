mod api;
mod app;
mod screens;
mod state;
mod voice_bridge;
mod ws;

use leptos::prelude::*;

fn main() {
    mount_to_body(app::App);
}
