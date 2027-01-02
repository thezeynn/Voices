use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::ipc::{Channel, InvokeResponseBody};

static CAPTURE_RUNNING: AtomicBool = AtomicBool::new(false);
static CAPTURE_GEN: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Serialize)]
pub struct CaptureSource {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub thumbnail: String,
}

#[cfg(target_os = "windows")]
fn downscale_rgba_into_rgb(
    src: &image::RgbaImage,
    dst_rgb: &mut Vec<u8>,
    dst_w: u32,
    dst_h: u32,
) {
    let src_w = src.width().max(1);
    let src_h = src.height().max(1);
    let src_raw = src.as_raw();
    let needed = (dst_w * dst_h * 3) as usize;
    if dst_rgb.len() != needed {
        dst_rgb.resize(needed, 0);
    }

    // Fast single-pass RGBA->RGB downscale into pre-allocated buffer
    for dy in 0..dst_h {
        let sy = ((dy as u64 * src_h as u64) / dst_h as u64) as usize;
        let src_row = sy * (src_w as usize) * 4;
        let dst_row = (dy as usize) * (dst_w as usize) * 3;
        for dx in 0..dst_w {
            let sx = ((dx as u64 * src_w as u64) / dst_w as u64) as usize;
            let si = src_row + sx * 4;
            let di = dst_row + (dx as usize) * 3;
            dst_rgb[di] = src_raw[si];
            dst_rgb[di + 1] = src_raw[si + 1];
            dst_rgb[di + 2] = src_raw[si + 2];
        }
    }
}

#[cfg(target_os = "windows")]
fn draw_cursor_on_rgb(rgb: &mut [u8], w: i32, h: i32, cx: i32, cy: i32) {
    // Classic 12x17 arrow cursor mask: 0 = transparent, 1 = dark outline, 2 = white fill
    const CURSOR: [&[u8]; 17] = [
        b"100000000000",
        b"110000000000",
        b"121000000000",
        b"122100000000",
        b"122210000000",
        b"122221000000",
        b"122222100000",
        b"122222210000",
        b"122222221000",
        b"122222222100",
        b"122222111110",
        b"122122100000",
        b"121012210000",
        b"110012210000",
        b"100001221000",
        b"000001221000",
        b"000000110000",
    ];
    for (row, line) in CURSOR.iter().enumerate() {
        let py = cy + row as i32;
        if py < 0 || py >= h {
            continue;
        }
        for (col, &ch) in line.iter().enumerate() {
            if ch == b'0' {
                continue;
            }
            let px = cx + col as i32;
            if px < 0 || px >= w {
                continue;
            }
            let idx = ((py * w + px) * 3) as usize;
            if ch == b'1' {
                rgb[idx] = 16;
                rgb[idx + 1] = 16;
                rgb[idx + 2] = 16;
            } else {
                rgb[idx] = 255;
                rgb[idx + 1] = 255;
                rgb[idx + 2] = 255;
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn get_visible_cursor_pos() -> Option<(i32, i32)> {
    use windows::Win32::UI::WindowsAndMessaging::{GetCursorInfo, CURSORINFO, CURSOR_SHOWING};
    let mut ci = CURSORINFO {
        cbSize: std::mem::size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        if GetCursorInfo(&mut ci).is_ok() && (ci.flags.0 & CURSOR_SHOWING.0) != 0 {
            return Some((ci.ptScreenPos.x, ci.ptScreenPos.y));
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn encode_jpeg_into(
    rgb_buf: &[u8],
    w: u32,
    h: u32,
    quality: u8,
    out_buf: &mut Vec<u8>,
) -> bool {
    use image::codecs::jpeg::JpegEncoder;
    use image::ExtendedColorType;
    out_buf.clear();
    let mut encoder = JpegEncoder::new_with_quality(out_buf, quality);
    encoder.encode(rgb_buf, w, h, ExtendedColorType::Rgb8).is_ok()
}

#[tauri::command]
pub async fn list_capture_sources() -> Vec<CaptureSource> {
    #[cfg(target_os = "windows")]
    {
        tauri::async_runtime::spawn_blocking(|| {
            use base64::Engine;
            let mut sources = Vec::new();
            let mut rgb_buf = Vec::new();
            let mut jpeg_buf = Vec::new();

            if let Ok(monitors) = xcap::Monitor::all() {
                for (idx, m) in monitors.into_iter().enumerate() {
                    let id_num = m.id().unwrap_or(idx as u32);
                    let name = m
                        .name()
                        .ok()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| format!("Ekran {}", idx + 1));
                    let thumb = m
                        .capture_image()
                        .ok()
                        .and_then(|img| {
                            downscale_rgba_into_rgb(&img, &mut rgb_buf, 320, 180);
                            if encode_jpeg_into(&rgb_buf, 320, 180, 65, &mut jpeg_buf) {
                                Some(format!(
                                    "data:image/jpeg;base64,{}",
                                    base64::engine::general_purpose::STANDARD.encode(&jpeg_buf)
                                ))
                            } else {
                                None
                            }
                        })
                        .unwrap_or_default();
                    sources.push(CaptureSource {
                        id: format!("monitor:{id_num}"),
                        kind: "monitor".into(),
                        title: name,
                        thumbnail: thumb,
                    });
                }
            }

            if let Ok(windows) = xcap::Window::all() {
                let mut win_count = 0usize;
                for w in windows {
                    if win_count >= 12 {
                        break;
                    }
                    if w.is_minimized().unwrap_or(false) {
                        continue;
                    }
                    let title = w.title().unwrap_or_default();
                    if title.trim().is_empty() {
                        continue;
                    }
                    let width = w.width().unwrap_or(0);
                    let height = w.height().unwrap_or(0);
                    if width < 160 || height < 100 {
                        continue;
                    }
                    let Ok(id_num) = w.id() else {
                        continue;
                    };
                    let Ok(img) = w.capture_image() else {
                        continue;
                    };
                    downscale_rgba_into_rgb(&img, &mut rgb_buf, 320, 180);
                    if !encode_jpeg_into(&rgb_buf, 320, 180, 65, &mut jpeg_buf) {
                        continue;
                    }
                    let thumb = format!(
                        "data:image/jpeg;base64,{}",
                        base64::engine::general_purpose::STANDARD.encode(&jpeg_buf)
                    );
                    sources.push(CaptureSource {
                        id: format!("window:{id_num}"),
                        kind: "window".into(),
                        title,
                        thumbnail: thumb,
                    });
                    win_count += 1;
                }
            }

            sources
        })
        .await
        .unwrap_or_default()
    }
    #[cfg(not(target_os = "windows"))]
    {
        Vec::new()
    }
}

#[tauri::command]
pub fn stop_native_capture() {
    CAPTURE_GEN.fetch_add(1, Ordering::SeqCst);
    CAPTURE_RUNNING.store(false, Ordering::SeqCst);
}

#[tauri::command]
pub fn start_native_capture(
    source_id: String,
    on_frame: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let my_gen = CAPTURE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        CAPTURE_RUNNING.store(true, Ordering::SeqCst);

        let (kind, raw_id) = source_id
            .split_once(':')
            .ok_or_else(|| "Geçersiz ekran kaynağı".to_string())?;
        let target_id: u32 = raw_id
            .parse()
            .map_err(|_| "Geçersiz kaynak kimliği".to_string())?;
        let is_monitor = kind == "monitor";

        std::thread::spawn(move || {
            let frame_interval = Duration::from_millis(33); // ~30 FPS
            // Pre-allocated reusable buffers to minimize per-frame heap churn
            let mut rgb_buf = vec![0u8; 1280 * 720 * 3];
            let mut jpeg_buf = Vec::with_capacity(64 * 1024);

            // Resolve the target monitor/window once instead of enumerating all handles every frame
            let cached_monitor = if is_monitor {
                xcap::Monitor::all()
                    .ok()
                    .and_then(|list| list.into_iter().find(|m| m.id().ok() == Some(target_id)))
            } else {
                None
            };
            let cached_window = if !is_monitor {
                xcap::Window::all()
                    .ok()
                    .and_then(|list| list.into_iter().find(|w| w.id().ok() == Some(target_id)))
            } else {
                None
            };

            while CAPTURE_RUNNING.load(Ordering::SeqCst)
                && CAPTURE_GEN.load(Ordering::SeqCst) == my_gen
            {
                let start = Instant::now();
                let mut src_rect: Option<(i32, i32, u32, u32)> = None;

                let img_opt = if is_monitor {
                    cached_monitor.as_ref().and_then(|m| {
                        let mx = m.x().unwrap_or(0);
                        let my = m.y().unwrap_or(0);
                        let mw = m.width().unwrap_or(1280).max(1);
                        let mh = m.height().unwrap_or(720).max(1);
                        src_rect = Some((mx, my, mw, mh));
                        m.capture_image().ok()
                    })
                } else {
                    cached_window.as_ref().and_then(|w| {
                        let wx = w.x().unwrap_or(0);
                        let wy = w.y().unwrap_or(0);
                        let ww = w.width().unwrap_or(1280).max(1);
                        let wh = w.height().unwrap_or(720).max(1);
                        src_rect = Some((wx, wy, ww, wh));
                        w.capture_image().ok()
                    })
                };

                if let Some(rgba) = img_opt {
                    downscale_rgba_into_rgb(&rgba, &mut rgb_buf, 1280, 720);

                    // Draw cursor whenever Windows reports it as visible (CURSOR_SHOWING != 0).
                    // In FPS games like CS2 during combat, CURSOR_SHOWING is 0 so it stays hidden;
                    // in menus, desktop, or normal windows where the OS cursor is visible, it is drawn.
                    if let (Some((rx0, ry0, rw, rh)), Some((gx, gy))) =
                        (src_rect, get_visible_cursor_pos())
                    {
                        let rx = gx - rx0;
                        let ry = gy - ry0;
                        if rx >= 0 && ry >= 0 && rx < rw as i32 && ry < rh as i32 {
                            let sx = ((rx as i64 * 1280) / rw as i64) as i32;
                            let sy = ((ry as i64 * 720) / rh as i64) as i32;
                            draw_cursor_on_rgb(&mut rgb_buf, 1280, 720, sx, sy);
                        }
                    }

                    if encode_jpeg_into(&rgb_buf, 1280, 720, 72, &mut jpeg_buf) {
                        if on_frame
                            .send(InvokeResponseBody::Raw(jpeg_buf.clone()))
                            .is_err()
                        {
                            break;
                        }
                    }
                } else {
                    break;
                }

                let elapsed = start.elapsed();
                if elapsed < frame_interval {
                    std::thread::sleep(frame_interval - elapsed);
                }
            }
            if CAPTURE_GEN.load(Ordering::SeqCst) == my_gen {
                CAPTURE_RUNNING.store(false, Ordering::SeqCst);
            }
        });
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (source_id, on_frame);
        Err("Native ekran yakalama yalnızca Windows'ta desteklenir".into())
    }
}
