mod icons;
mod manage;
mod registry;
mod scan;

use std::sync::{Arc, Mutex};

use tauri::{
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    ActivationPolicy, AppHandle, Emitter, Manager, WindowEvent,
};

use icons::Icons;
use manage::Managed;
use scan::{Proc, Scanner};

type Latest = Arc<Mutex<Vec<Proc>>>;

/// Timestamp of the last "hide on focus loss". Lets the tray click that caused
/// the blur dismiss the popover instead of instantly reopening it.
#[derive(Default)]
struct LastHide(Mutex<Option<std::time::Instant>>);

#[tauri::command]
fn get_snapshot(latest: tauri::State<Latest>) -> Vec<Proc> {
    latest.lock().unwrap().clone()
}

#[tauri::command]
fn stop_process(managed: tauri::State<Arc<Managed>>, pid: u32, force: Option<bool>) -> Result<(), String> {
    manage::stop(&managed, pid, force.unwrap_or(false))
}

#[tauri::command]
fn restart_capture(
    app: AppHandle,
    managed: tauri::State<Arc<Managed>>,
    pid: u32,
    force: Option<bool>,
) -> Result<u32, String> {
    manage::restart_capture(&app, &managed, pid, force.unwrap_or(false))
}

#[tauri::command]
fn get_logs(managed: tauri::State<Arc<Managed>>, pid: u32) -> Vec<String> {
    managed.logs_for(pid)
}

#[tauri::command]
fn to_terminal(managed: tauri::State<Arc<Managed>>, pid: u32) -> Result<(), String> {
    manage::handoff_terminal(&managed, pid)
}

#[tauri::command]
fn terminal_run(pid: u32, force: Option<bool>) -> Result<(), String> {
    manage::terminal_run(pid, force.unwrap_or(false))
}

#[tauri::command]
fn source_icon(icons: tauri::State<Arc<Icons>>, source_id: String) -> Option<String> {
    icons.resolve(&source_id)
}

/// Open a folder/file in Finder (or a URL in the browser) via the OS opener.
/// Done in Rust rather than the JS opener plugin to avoid its path-scope gating.
#[tauri::command]
fn open_target(target: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let prog = "open";
    #[cfg(target_os = "linux")]
    let prog = "xdg-open";
    #[cfg(target_os = "windows")]
    let prog = "explorer";
    std::process::Command::new(prog)
        .arg(&target)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Show a notification. In a real `.app` bundle we use the native plugin (proper
/// app identity + clickable → onAction). In `tauri dev` the binary isn't a
/// registered bundle, so UNUserNotificationCenter stays silent — fall back to
/// AppleScript, which works for any process.
#[tauri::command]
fn notify(app: AppHandle, title: String, body: String) {
    let bundled = std::env::current_exe()
        .map(|p| p.to_string_lossy().contains(".app/Contents/MacOS"))
        .unwrap_or(false);
    if bundled {
        use tauri_plugin_notification::NotificationExt;
        let _ = app.notification().builder().title(title).body(body).show();
    } else {
        let script = format!(
            "display notification {} with title {}",
            as_quote(&body),
            as_quote(&title)
        );
        let _ = std::process::Command::new("osascript")
            .arg("-e")
            .arg(script)
            .spawn();
    }
}

fn as_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let managed: Arc<Managed> = Arc::new(Managed::default());
    let latest: Latest = Arc::new(Mutex::new(Vec::new()));
    let icons: Arc<Icons> = Arc::new(Icons::default());

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .manage(managed.clone())
        .manage(latest.clone())
        .manage(icons.clone())
        .manage(LastHide::default())
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            stop_process,
            restart_capture,
            get_logs,
            to_terminal,
            terminal_run,
            source_icon,
            open_target,
            notify
        ])
        .setup(move |app| {
            // Menu-bar app: no Dock icon, no app menu.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(ActivationPolicy::Accessory);

            build_tray(app)?;

            // Popover behaviour: closing the window only hides it; in release it
            // also hides when it loses focus (click-away).
            if let Some(win) = app.get_webview_window("main") {
                let w = win.clone();
                win.on_window_event(move |event| match event {
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        let _ = w.hide();
                    }
                    // Click-away: hide when the popover loses focus.
                    WindowEvent::Focused(false) => {
                        let _ = w.hide();
                        if let Some(s) = w.try_state::<LastHide>() {
                            *s.0.lock().unwrap() = Some(std::time::Instant::now());
                        }
                    }
                    _ => {}
                });
            }

            // Background scanner → pushes snapshots to the UI every 2s.
            let handle = app.handle().clone();
            let managed_bg = managed.clone();
            let latest_bg = latest.clone();
            let icons_bg = icons.clone();
            std::thread::spawn(move || {
                let mut scanner = Scanner::new(icons_bg);
                loop {
                    let snap = scanner.snapshot(&managed_bg.pids());
                    *latest_bg.lock().unwrap() = snap.clone();
                    let _ = handle.emit("snapshot", &snap);
                    std::thread::sleep(std::time::Duration::from_millis(2000));
                }
            });

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building ProcPillar")
        .run(|_app, _event| {});
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open ProcPillar", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &PredefinedMenuItem::separator(app)?, &quit])?;

    TrayIconBuilder::with_id("main")
        .icon(tray_icon())
        .icon_as_template(true)
        .tooltip("ProcPillar")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "quit" => app.exit(0),
            "open" => toggle_window(app, None),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } = event
            {
                toggle_window(tray.app_handle(), Some(rect));
            }
        })
        .build(app)?;
    Ok(())
}

/// Toggle the popover. When a tray `rect` is supplied, anchor the window
/// centered beneath the menu-bar icon.
fn toggle_window(app: &AppHandle, rect: Option<tauri::Rect>) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    if win.is_visible().unwrap_or(false) {
        let _ = win.hide();
        return;
    }
    // If a click-away just hid us (this very tray click caused the blur), don't reopen.
    if let Some(s) = app.try_state::<LastHide>() {
        if let Some(t) = *s.0.lock().unwrap() {
            if t.elapsed() < std::time::Duration::from_millis(300) {
                return;
            }
        }
    }
    if let Some(rect) = rect {
        let scale = win.scale_factor().unwrap_or(1.0);
        let pos = rect.position.to_physical::<f64>(scale);
        let size = rect.size.to_physical::<f64>(scale);
        if let Ok(win_size) = win.outer_size() {
            let x = pos.x + size.width / 2.0 - win_size.width as f64 / 2.0;
            let y = pos.y + size.height + 6.0;
            let _ = win.set_position(tauri::PhysicalPosition {
                x: x.max(8.0) as i32,
                y: y as i32,
            });
        }
    }
    let _ = win.show();
    let _ = win.set_focus();
}

/// A small monochrome "three pillars" template icon, drawn in code so the app
/// has no external menu-bar asset dependency. Template images use the alpha
/// channel only; macOS tints them to match the menu bar.
fn fill_dot(buf: &mut [u8], w: usize, h: usize, cx: f32, cy: f32, r: f32) {
    let r2 = r * r;
    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            if dx * dx + dy * dy <= r2 {
                let i = (y * w + x) * 4;
                buf[i] = 255;
                buf[i + 1] = 255;
                buf[i + 2] = 255;
                buf[i + 3] = 255;
            }
        }
    }
}

fn fill_line(buf: &mut [u8], w: usize, h: usize, x0: f32, y0: f32, x1: f32, y1: f32, th: f32) {
    let n = 24;
    for s in 0..=n {
        let t = s as f32 / n as f32;
        fill_dot(buf, w, h, x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, th);
    }
}

/// A small monochrome caterpillar — the "ProcPillar" (cater-pillar) mascot — for
/// the menu bar. As a template image macOS uses only the alpha and tints it to
/// match the bar (light/dark).
fn tray_icon() -> Image<'static> {
    const W: usize = 36;
    const H: usize = 36;
    let mut buf = vec![0u8; W * H * 4];
    // antennae
    fill_line(&mut buf, W, H, 27.6, 13.5, 25.8, 8.6, 0.8);
    fill_line(&mut buf, W, H, 29.6, 13.5, 31.6, 8.6, 0.8);
    fill_dot(&mut buf, W, H, 25.8, 8.3, 1.3);
    fill_dot(&mut buf, W, H, 31.6, 8.3, 1.3);
    // body segments in a gentle wave, head a touch bigger on the right
    fill_dot(&mut buf, W, H, 6.5, 22.0, 4.4);
    fill_dot(&mut buf, W, H, 12.5, 19.4, 4.7);
    fill_dot(&mut buf, W, H, 18.4, 22.0, 4.7);
    fill_dot(&mut buf, W, H, 24.0, 19.4, 4.8);
    fill_dot(&mut buf, W, H, 29.0, 18.2, 5.2);
    Image::new_owned(buf, W as u32, H as u32)
}
