use std::sync::{Mutex, OnceLock};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayParticipant {
    pub id: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub is_speaking: bool,
    pub is_muted: bool,
    pub is_deafened: bool,
}

#[derive(Default)]
struct OverlayState {
    active: bool,
    main_focused: bool,
    participants: Vec<OverlayParticipant>,
    visible: bool,
}

static OVERLAY_STATE: OnceLock<Mutex<OverlayState>> = OnceLock::new();

fn state() -> &'static Mutex<OverlayState> {
    OVERLAY_STATE.get_or_init(|| {
        Mutex::new(OverlayState {
            active: false,
            main_focused: true,
            participants: Vec::new(),
            visible: false,
        })
    })
}

#[cfg(target_os = "windows")]
fn configure_windows_overlay(win: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };
    if let Ok(hwnd_raw) = win.hwnd() {
        let hwnd = HWND(hwnd_raw.0 as _);
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let flags = (WS_EX_NOACTIVATE.0
                | WS_EX_TOOLWINDOW.0
                | WS_EX_TRANSPARENT.0
                | WS_EX_LAYERED.0) as isize;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | flags);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

#[cfg(target_os = "windows")]
fn assert_topmost(win: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };
    if let Ok(hwnd_raw) = win.hwnd() {
        let hwnd = HWND(hwnd_raw.0 as _);
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

pub fn init_overlay_window(app: &tauri::AppHandle) {
    if app.get_webview_window("voice_overlay").is_some() {
        return;
    }
    let builder = WebviewWindowBuilder::new(
        app,
        "voice_overlay",
        WebviewUrl::App("index.html?overlay=1".into()),
    )
    .title("Voices Overlay")
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .shadow(false)
    .focused(false)
    .visible(false)
    .inner_size(270.0, 440.0)
    .position(14.0, 14.0);

    if let Ok(win) = builder.build() {
        let _ = win.set_ignore_cursor_events(true);
        #[cfg(target_os = "windows")]
        configure_windows_overlay(&win);

        // Keep overlay above borderless/fullscreen games while visible
        let handle = app.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_millis(1200));
            let is_vis = state().lock().map(|s| s.visible).unwrap_or(false);
            if is_vis {
                if let Some(w) = handle.get_webview_window("voice_overlay") {
                    #[cfg(target_os = "windows")]
                    assert_topmost(&w);
                }
            }
        });
    }
}

fn sync_overlay_visibility(app: &tauri::AppHandle) {
    let should_show = {
        let mut s = match state().lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let show = s.active && !s.participants.is_empty() && !s.main_focused;
        s.visible = show;
        show
    };

    if let Some(win) = app.get_webview_window("voice_overlay") {
        if should_show {
            let _ = win.show();
            let _ = win.set_ignore_cursor_events(true);
            #[cfg(target_os = "windows")]
            assert_topmost(&win);
        } else {
            let _ = win.hide();
        }
    }
}

pub fn on_main_focus_changed(app: &tauri::AppHandle, focused: bool) {
    if let Ok(mut s) = state().lock() {
        s.main_focused = focused;
    }
    sync_overlay_visibility(app);
}

#[tauri::command]
pub fn update_voice_overlay(
    app: tauri::AppHandle,
    active: bool,
    participants: Vec<OverlayParticipant>,
) {
    if let Ok(mut s) = state().lock() {
        s.active = active;
        s.participants = participants.clone();
    }
    let _ = app.emit_to("voice_overlay", "voice-overlay-update", &participants);
    sync_overlay_visibility(&app);
}

#[tauri::command]
pub fn get_voice_overlay_state() -> Vec<OverlayParticipant> {
    state()
        .lock()
        .map(|s| s.participants.clone())
        .unwrap_or_default()
}
