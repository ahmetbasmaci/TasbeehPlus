pub mod ai;
pub mod audio;
pub mod autostart;
pub mod commands;
pub mod config;
pub mod domain;
pub mod file_dialog;
pub mod focus_guard;
pub mod hotkey;
pub mod logger;
pub mod single_instance;
pub mod sound;
pub mod storage;
pub mod updates;
pub mod vibrancy;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use chrono::Datelike;
use parking_lot::Mutex;
use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Monitor, WebviewUrl,
    WebviewWindowBuilder, WindowEvent,
};

use crate::audio::pipeline::AudioPipeline;
use crate::commands::AppState;
use crate::config::AppPaths;
use crate::domain::{CelebrationPayload, HudSettings, PipelineStatus, ReminderPayload};
use crate::storage::db::Database;

/// The floating counter shows this many wirds and scrolls the rest, so it never grows with the list.
const HUD_VISIBLE_WIRDS: usize = 3;
static HUD_PROGRAMMATIC_MOVE: AtomicBool = AtomicBool::new(false);
static HUD_MOVE_SEQ: AtomicU64 = AtomicU64::new(0);
static EXPLICIT_EXIT: AtomicBool = AtomicBool::new(false);
static APP_READY: AtomicBool = AtomicBool::new(false);
static HUD_CREATING: AtomicBool = AtomicBool::new(false);
static OVERLAY_CREATING: AtomicBool = AtomicBool::new(false);
static MAIN_CREATING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OverlayItem {
    Reminder {
        id: u64,
        data: ReminderPayload,
    },
    Celebration {
        id: u64,
        data: CelebrationPayload,
    },
}

static OVERLAY_SEQ: AtomicU64 = AtomicU64::new(1);
static CURRENT_OVERLAY: Mutex<Option<OverlayItem>> = Mutex::new(None);
static OVERLAY_QUEUE: Mutex<VecDeque<OverlayItem>> = Mutex::new(VecDeque::new());

/// Pure work-area representation (logical pixels) so multi-monitor positioning can be unit tested.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LogicalRect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl LogicalRect {
    pub fn from_monitor(mon: &Monitor) -> Self {
        let scale = mon.scale_factor();
        let area = mon.work_area();
        let left = area.position.x as f64 / scale;
        let top = area.position.y as f64 / scale;
        Self {
            left,
            top,
            right: left + area.size.width as f64 / scale,
            bottom: top + area.size.height as f64 / scale,
        }
    }

    pub fn contains_point(&self, x: f64, y: f64) -> bool {
        x >= self.left - 32.0 && x <= self.right + 32.0 && y >= self.top - 32.0 && y <= self.bottom + 32.0
    }
}

/// Computes the HUD top-left logical coordinate without dragging it off a secondary monitor
/// unless that monitor has been disconnected.
pub fn resolve_hud_position(
    hud: &HudSettings,
    width: f64,
    height: f64,
    monitors: &[(Option<String>, LogicalRect)],
    primary: LogicalRect,
) -> (f64, f64) {
    let margin = 16.0;
    if hud.position == "custom" {
        let cx = hud.custom_x.unwrap_or(primary.left + margin);
        let cy = hud.custom_y.unwrap_or(primary.top + margin);
        let target_area = hud
            .monitor_name
            .as_deref()
            .and_then(|wanted| monitors.iter().find(|(n, _)| n.as_deref() == Some(wanted)).map(|(_, r)| *r))
            .or_else(|| monitors.iter().find(|(_, r)| r.contains_point(cx + width * 0.5, cy + height * 0.5)).map(|(_, r)| *r))
            .unwrap_or(primary);
        return (
            cx.clamp(target_area.left + 4.0, (target_area.right - width - 4.0).max(target_area.left + 4.0)),
            cy.clamp(target_area.top + 4.0, (target_area.bottom - height - 4.0).max(target_area.top + 4.0)),
        );
    }

    match hud.position.as_str() {
        "top-right" => ((primary.right - width - margin).max(primary.left + 8.0), primary.top + margin),
        "bottom-left" => (primary.left + margin, (primary.bottom - height - margin).max(primary.top + 8.0)),
        "bottom-right" => (
            (primary.right - width - margin).max(primary.left + 8.0),
            (primary.bottom - height - margin).max(primary.top + 8.0),
        ),
        _ => (primary.left + margin, primary.top + margin),
    }
}

fn monitor_areas_for_app(app: &AppHandle) -> (Vec<(Option<String>, LogicalRect)>, LogicalRect) {
    let fallback = LogicalRect {
        left: 0.0,
        top: 0.0,
        right: 1280.0,
        bottom: 720.0,
    };
    let monitors: Vec<(Option<String>, LogicalRect)> = app
        .available_monitors()
        .unwrap_or_default()
        .into_iter()
        .map(|m| (m.name().cloned(), LogicalRect::from_monitor(&m)))
        .collect();
    let primary = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| LogicalRect::from_monitor(&m))
        .or_else(|| monitors.first().map(|(_, r)| *r))
        .unwrap_or(fallback);
    (monitors, primary)
}

pub fn has_visible_meter_window(app: &AppHandle) -> bool {
    ["main", "hud"].iter().any(|label| {
        app.get_webview_window(label)
            .is_some_and(|w| w.is_visible().unwrap_or(false))
    })
}

fn is_meeting_quiet_now(app: &AppHandle) -> bool {
    let enabled = app
        .try_state::<AppState>()
        .and_then(|s| s.db.get_settings().ok())
        .map(|s| s.meeting_mode_enabled)
        .unwrap_or(true);
    enabled && focus_guard::is_quiet_focus_active()
}

pub fn play_sound_if_enabled(app: &AppHandle, effect: sound::SoundEffect) {
    if matches!(
        effect,
        sound::SoundEffect::Reminder | sound::SoundEffect::WirdComplete | sound::SoundEffect::AllWirdsComplete
    ) && is_meeting_quiet_now(app)
    {
        return;
    }
    let enabled = app
        .try_state::<AppState>()
        .and_then(|state| state.db.get_settings().ok())
        .map(|s| s.sounds_enabled)
        .unwrap_or(true);
    if enabled {
        sound::play(effect);
    }
}

pub fn pending_overlay_item() -> Option<OverlayItem> {
    CURRENT_OVERLAY.lock().clone()
}

pub fn dismiss_current_overlay(app: &AppHandle) {
    let next = OVERLAY_QUEUE.lock().pop_front();
    if let Some(item) = next {
        display_overlay_item(app, item);
    } else {
        *CURRENT_OVERLAY.lock() = None;
        if let Some(win) = app.get_webview_window("overlay") {
            let _ = win.hide();
        }
    }
}

fn overlay_dimensions(item: &OverlayItem) -> (f64, f64) {
    match item {
        OverlayItem::Reminder { data, .. } => {
            let extra = if data.phrase.chars().count() > 45 { 44.0 } else { 0.0 };
            (440.0, 240.0 + extra)
        }
        OverlayItem::Celebration { data, .. } => {
            let extra = if data.dhikr_name.chars().count() > 45 { 52.0 } else { 0.0 };
            (460.0, 320.0 + extra)
        }
    }
}

fn enqueue_overlay(app: &AppHandle, item: OverlayItem) {
    if is_meeting_quiet_now(app) {
        logger::log("FOCUS", "Suppressing overlay card during active meeting or presentation");
        return;
    }
    let should_show_now = {
        let current = CURRENT_OVERLAY.lock();
        if current.is_some() {
            let mut q = OVERLAY_QUEUE.lock();
            if q.len() < 8 {
                q.push_back(item.clone());
            }
            false
        } else {
            true
        }
    };
    if should_show_now {
        display_overlay_item(app, item);
    }
}

fn display_overlay_item(app: &AppHandle, item: OverlayItem) {
    let (width, height) = overlay_dimensions(&item);
    *CURRENT_OVERLAY.lock() = Some(item.clone());
    let (_, primary) = monitor_areas_for_app(app);
    let x = (primary.right - width - 20.0).max(primary.left + 12.0);
    let y = (primary.bottom - height - 20.0).max(primary.top + 12.0);

    if let Some(win) = app.get_webview_window("overlay") {
        let _ = win.set_size(LogicalSize::new(width, height));
        let _ = win.set_position(LogicalPosition::new(x, y));
        let _ = win.emit("tasbeeh://overlay-item", &item);
        let _ = win.show();
        return;
    }

    let create_overlay = move |app_handle: AppHandle| {
        let builder = WebviewWindowBuilder::new(
            &app_handle,
            "overlay",
            WebviewUrl::App("overlay.html".into()),
        )
        .title("تنبيه تسبيح بلس")
        .inner_size(width, height)
        .position(x, y)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(true);

        if let Err(err) = builder.build() {
            logger::log("OVERLAY", &format!("Failed to create overlay window: {err}"));
            *CURRENT_OVERLAY.lock() = None;
        }
        OVERLAY_CREATING.store(false, Ordering::SeqCst);
    };

    if OVERLAY_CREATING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    // Creating a WebView2 window synchronously inside a Windows IPC/UI callback deadlocks WebView2.
    if APP_READY.load(Ordering::SeqCst) {
        let app_clone = app.clone();
        thread::spawn(move || create_overlay(app_clone));
    } else {
        create_overlay(app.clone());
    }
}

pub fn toggle_mic(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let st = state.pipeline.status();
    if !st.models_ready {
        return;
    }
    if st.is_listening {
        state.pipeline.stop_listening();
        play_sound_if_enabled(app, sound::SoundEffect::MicOff);
    } else if state.pipeline.start_listening().is_ok() {
        play_sound_if_enabled(app, sound::SoundEffect::MicOn);
    }
}

/// Silent global hotkey increment (+1) for shared offices or quiet spaces.
pub fn silent_manual_count(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let target_dhikr_id = state
        .pipeline
        .active_queue()
        .and_then(|q| q.current_dhikr_id())
        .or_else(|| {
            state.db.get_dashboard_snapshot().ok().and_then(|snap| {
                snap.wirds
                    .iter()
                    .filter(|w| !w.is_completed_today)
                    .max_by(|a, b| a.progress_percent.total_cmp(&b.progress_percent))
                    .or_else(|| snap.wirds.first())
                    .map(|w| w.dhikr_id)
            })
        });
    let Some(dhikr_id) = target_dhikr_id else {
        return;
    };
    let settings = state.db.get_settings().unwrap_or_default();
    if let Ok(Some(cel)) = state
        .db
        .record_tasbeeh(dhikr_id, 1, 0, "", 1.0, settings.celebrations_enabled)
    {
        show_celebration_overlay(app, &cel);
    }
    let (_, queue_done, next_q) = state.pipeline.advance_queue_hit(dhikr_id, 1);
    if queue_done {
        if let Some(q) = next_q {
            show_celebration_overlay(
                app,
                &CelebrationPayload {
                    dhikr_name: q.title,
                    daily_target: q.steps.iter().map(|s| s.target).sum(),
                    all_wirds_completed: false,
                },
            );
        }
    }
    if let Ok(mut snap) = state.db.get_dashboard_snapshot() {
        snap.active_queue = state.pipeline.active_queue();
        let _ = app.emit("tasbeeh://snapshot-updated", &snap);
    }
}

pub fn show_reminder_overlay(app: &AppHandle, payload: &ReminderPayload) {
    play_sound_if_enabled(app, sound::SoundEffect::Reminder);
    let id = OVERLAY_SEQ.fetch_add(1, Ordering::Relaxed);
    enqueue_overlay(
        app,
        OverlayItem::Reminder {
            id,
            data: payload.clone(),
        },
    );
}

pub fn show_celebration_overlay(app: &AppHandle, payload: &CelebrationPayload) {
    let effect = if payload.all_wirds_completed {
        sound::SoundEffect::AllWirdsComplete
    } else {
        sound::SoundEffect::WirdComplete
    };
    play_sound_if_enabled(app, effect);
    let id = OVERLAY_SEQ.fetch_add(1, Ordering::Relaxed);
    enqueue_overlay(
        app,
        OverlayItem::Celebration {
            id,
            data: payload.clone(),
        },
    );
}

pub fn sync_hud_window(app: &AppHandle, hud: &HudSettings, active_wird_count: usize) {
    if !hud.enabled {
        // Hide instead of destroy so toggling the HUD off/on is instantaneous (0ms) and
        // never triggers WebView2 teardown/recreation deadlocks on Windows.
        if let Some(win) = app.get_webview_window("hud") {
            let _ = win.hide();
        }
        return;
    }

    let scale_mul: f64 = match hud.scale.as_str() {
        "sm" => 0.90,
        "lg" => 1.14,
        _ => 1.0,
    };

    let (base_w, base_h) = if hud.collapsed {
        (356.0, 62.0)
    } else {
        match hud.layout.as_str() {
            "minimal" => (356.0, 66.0),
            "compact" => (402.0, 128.0),
            _ => {
                let wird_rows = if hud.show_wirds {
                    active_wird_count.clamp(1, HUD_VISIBLE_WIRDS)
                } else {
                    0
                };
                (392.0, 102.0 + 39.0 * wird_rows as f64)
            }
        }
    };

    let width = (base_w * scale_mul).round();
    let height = (base_h * scale_mul).round();
    let (monitors, primary) = monitor_areas_for_app(app);
    let (x, y) = resolve_hud_position(hud, width, height, &monitors, primary);

    if let Some(existing) = app.get_webview_window("hud") {
        HUD_PROGRAMMATIC_MOVE.store(true, Ordering::SeqCst);
        let _ = existing.set_size(LogicalSize::new(width, height));
        let _ = existing.set_position(LogicalPosition::new(x, y));
        let _ = existing.emit("tasbeeh://hud-config", hud);
        let _ = existing.set_always_on_top(true);
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_ignore_cursor_events(hud.click_through);
        HUD_PROGRAMMATIC_MOVE.store(false, Ordering::SeqCst);
        return;
    }

    if HUD_CREATING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    let hud_clone = hud.clone();
    let create_hud = move |app_handle: AppHandle| {
        HUD_PROGRAMMATIC_MOVE.store(true, Ordering::SeqCst);
        let builder = WebviewWindowBuilder::new(&app_handle, "hud", WebviewUrl::App("hud.html".into()))
            .title("العدّاد العائم — تسبيح بلس")
            .inner_size(width, height)
            .position(x, y)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .focused(false)
            .visible(true);
        match builder.build() {
            Ok(created) => {
                vibrancy::apply_hud_acrylic(&created, true);
                let _ = created.set_always_on_top(true);
                let _ = created.show();
                let _ = created.set_ignore_cursor_events(hud_clone.click_through);
                let _ = created.emit("tasbeeh://hud-config", &hud_clone);
            }
            Err(err) => {
                logger::log("HUD", &format!("Failed to create HUD window: {err}"));
            }
        }
        HUD_PROGRAMMATIC_MOVE.store(false, Ordering::SeqCst);
        HUD_CREATING.store(false, Ordering::SeqCst);
    };

    // Creating a WebView2 window synchronously inside a Windows IPC/UI callback deadlocks WebView2.
    if APP_READY.load(Ordering::SeqCst) {
        let app_clone = app.clone();
        thread::spawn(move || create_hud(app_clone));
    } else {
        create_hud(app.clone());
    }
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }

    if MAIN_CREATING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    let (_, primary) = monitor_areas_for_app(app);
    let work_w = (primary.right - primary.left).max(800.0);
    let work_h = (primary.bottom - primary.top).max(560.0);
    let target_w = 1160.0_f64.min(work_w * 0.90).max(780.0);
    let target_h = 760.0_f64.min(work_h * 0.90).max(520.0);
    let is_dark = app
        .try_state::<AppState>()
        .and_then(|s| s.db.get_settings().ok())
        .map(|s| s.theme != "light")
        .unwrap_or(true);

    let create_main = move |app_handle: AppHandle| {
        let builder = WebviewWindowBuilder::new(&app_handle, "main", WebviewUrl::App("index.html".into()))
            .title("تسبيح بلس")
            .inner_size(target_w, target_h)
            .min_inner_size(780.0, 520.0)
            .center()
            .visible(true);

        match builder.build() {
            Ok(win) => {
                vibrancy::apply_main_window_chrome(&win, is_dark);
                let _ = win.set_focus();
            }
            Err(err) => {
                logger::log("APP", &format!("Failed to create main window: {err}"));
            }
        }
        MAIN_CREATING.store(false, Ordering::SeqCst);
    };

    // Tray & IPC callbacks run on the Windows UI thread; spawn off-thread after setup to avoid WebView2 deadlock.
    if APP_READY.load(Ordering::SeqCst) {
        let app_clone = app.clone();
        thread::spawn(move || create_main(app_clone));
    } else {
        create_main(app.clone());
    }
}

pub fn sync_tray_tooltip(app: &AppHandle, status: &PipelineStatus) {
    let Some(tray) = app.tray_by_id("main-tray") else {
        return;
    };
    let tooltip = if !status.models_ready {
        "تسبيح بلس — يتجهّز…"
    } else if status.snooze_until_epoch_ms.is_some() {
        "تسبيح بلس — متوقف مؤقتاً (مؤقّت)"
    } else if status.is_reconnecting {
        "تسبيح بلس — جاري إعادة توصيل المايك…"
    } else if status.is_listening {
        "تسبيح بلس — يستمع الآن"
    } else {
        "تسبيح بلس — المايك مغلق"
    };
    let _ = tray.set_tooltip(Some(tooltip));
}

pub fn exit_app(app: &AppHandle) {
    EXPLICIT_EXIT.store(true, Ordering::SeqCst);
    if let Some(state) = app.try_state::<AppState>() {
        state.pipeline.shutdown();
    }
    app.exit(0);
}

fn prepend_runtime_path(paths: &AppPaths) {
    if paths.sherpa_lib_dir.exists() {
        let mut new_paths = vec![paths.sherpa_lib_dir.clone()];
        let cur = std::env::var_os("PATH").unwrap_or_default();
        new_paths.extend(std::env::split_paths(&cur));
        if let Ok(joined) = std::env::join_paths(new_paths) {
            std::env::set_var("PATH", joined);
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let paths = AppPaths::discover();
    logger::init(paths.logs_dir.clone());
    logger::log("APP", &format!("Starting TasbeehPlus v{}", env!("CARGO_PKG_VERSION")));

    let Some(_instance_guard) = single_instance::acquire_or_focus_existing() else {
        logger::log("INSTANCE", "Another instance is already running; focusing existing window");
        return;
    };

    prepend_runtime_path(&paths);

    let db = Database::open(&paths.database_path)
        .expect("Failed to open TasbeehPlus SQLite database");

    let db_for_setup = db.clone();
    let paths_for_setup = paths.clone();
    let started_from_autostart = std::env::args().any(|a| a == "--autostart");

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let handle = app.handle().clone();
            single_instance::start_activation_listener(handle.clone());
            let pipeline = AudioPipeline::new(paths_for_setup.clone(), db_for_setup.clone(), handle.clone())?;
            let startup_settings = db_for_setup.get_settings().unwrap_or_default();
            if let Err(err) = autostart::sync(startup_settings.launch_on_startup) {
                logger::log("AUTOSTART", &err);
            }
            let hotkeys = hotkey::HotkeyManager::start(handle.clone(), &startup_settings.hud);

            app.manage(AppState {
                db: db_for_setup.clone(),
                pipeline: Arc::clone(&pipeline),
                hotkeys,
                updates: updates::Updates::start(handle.clone(), db_for_setup.clone()),
            });

            // Build native system tray with clear Arabic terminology and timed snooze
            let show_item = MenuItem::with_id(app, "show", "إظهار تسبيح بلس", true, None::<&str>)?;
            let toggle_hud_item = MenuItem::with_id(
                app,
                "toggle_hud",
                "إظهار / إخفاء العدّاد العائم",
                true,
                None::<&str>,
            )?;
            let toggle_hud_lock_item = MenuItem::with_id(
                app,
                "toggle_hud_lock",
                "تثبيت / فك تثبيت العدّاد العائم",
                true,
                None::<&str>,
            )?;
            let toggle_item =
                MenuItem::with_id(app, "toggle", "تشغيل / إغلاق المايك", true, None::<&str>)?;
            let snooze_30_item =
                MenuItem::with_id(app, "snooze_30", "إيقاف مؤقت 30 دقيقة", true, None::<&str>)?;
            let snooze_60_item =
                MenuItem::with_id(app, "snooze_60", "إيقاف مؤقت ساعة واحدة", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "خروج نهائي", true, None::<&str>)?;
            let tray_menu = Menu::with_items(
                app,
                &[
                    &show_item,
                    &toggle_hud_item,
                    &toggle_hud_lock_item,
                    &toggle_item,
                    &snooze_30_item,
                    &snooze_60_item,
                    &quit_item,
                ],
            )?;

            let _tray = TrayIconBuilder::with_id("main-tray")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("تسبيح بلس — يتجهّز…")
                .menu(&tray_menu)
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "show" => show_main_window(app),
                    "toggle_hud" => hotkey::toggle_hud(app),
                    "toggle_hud_lock" => hotkey::toggle_hud_lock(app),
                    "toggle" => toggle_mic(app),
                    "snooze_30" => {
                        if let Some(state) = app.try_state::<AppState>() {
                            state.pipeline.snooze_listening(30);
                            play_sound_if_enabled(app, sound::SoundEffect::MicOff);
                        }
                    }
                    "snooze_60" => {
                        if let Some(state) = app.try_state::<AppState>() {
                            state.pipeline.snooze_listening(60);
                            play_sound_if_enabled(app, sound::SoundEffect::MicOff);
                        }
                    }
                    "quit" => exit_app(app),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                })
                .build(app)?;

            // Auto-start listening cleanly once models finish loading
            let auto_pipeline = Arc::clone(&pipeline);
            thread::spawn(move || {
                for _ in 0..120 {
                    if auto_pipeline.status().models_ready {
                        let _ = auto_pipeline.start_listening();
                        break;
                    }
                    thread::sleep(Duration::from_millis(250));
                }
            });

            // Periodic gentle Dhikr reminder scheduler + midnight rollover + Friday Salawat nudge
            let rem_db = db_for_setup.clone();
            let rem_app = handle.clone();
            thread::spawn(move || {
                let mut last_tick = Instant::now();
                let mut last_local_date = chrono::Local::now().date_naive();
                let mut friday_nudged_date: Option<chrono::NaiveDate> = None;
                let mut idx = 0usize;
                loop {
                    thread::sleep(Duration::from_secs(30));
                    let settings = rem_db.get_settings().unwrap_or_default();
                    let now_local = chrono::Local::now();
                    let today = now_local.date_naive();
                    if today != last_local_date {
                        last_local_date = today;
                        if let Ok(mut snap) = rem_db.get_dashboard_snapshot() {
                            if let Some(st) = rem_app.try_state::<AppState>() {
                                snap.active_queue = st.pipeline.active_queue();
                            }
                            let _ = rem_app.emit("tasbeeh://snapshot-updated", &snap);
                            sync_hud_window(&rem_app, &settings.hud, snap.wirds.len());
                        }
                    }
                    if let Err(err) = rem_db.backup_daily() {
                        logger::log("DB", &format!("daily backup failed: {err}"));
                    }
                    let hour = chrono::Timelike::hour(&now_local);
                    if !settings.reminders_enabled || settings.is_quiet_at(hour) {
                        last_tick = Instant::now();
                        continue;
                    }

                    // Gentle Friday afternoon reminder for Salawat (once per Friday between 14:00-18:00).
                    if now_local.weekday() == chrono::Weekday::Fri
                        && (14..18).contains(&hour)
                        && friday_nudged_date != Some(today)
                    {
                        friday_nudged_date = Some(today);
                        show_reminder_overlay(
                            &rem_app,
                            &ReminderPayload {
                                dhikr_name: "ساعة الإجابة يوم الجمعة".to_string(),
                                phrase: "اللهم صل وسلم على نبينا محمد".to_string(),
                                subtitle: "أكثر من الصلاة على النبي ﷺ في هذه الساعات المباركة.".to_string(),
                                today_count: None,
                                daily_target: None,
                                remaining: None,
                                all_wirds_done: false,
                            },
                        );
                        last_tick = Instant::now();
                        continue;
                    }

                    let interval_mins: u64 = match settings.reminder_priority {
                        0 => 90,
                        2 => 20,
                        _ => 45,
                    };
                    if last_tick.elapsed() >= Duration::from_secs(interval_mins * 60) {
                        if let Ok(Some(mut payload)) = rem_db.build_smart_reminder(idx) {
                            if rem_db.get_habits_report().is_ok_and(|h| h.is_empty_hour(hour as usize)) {
                                payload.subtitle = "هذه ساعة يقلّ فيها ذكرك عادةً. تسبيحة الآن؟".to_string();
                            }
                            idx = idx.wrapping_add(1);
                            show_reminder_overlay(&rem_app, &payload);
                        }
                        last_tick = Instant::now();
                    }
                }
            });

            // Sync HUD on startup (created lazily only if enabled)
            let startup_wirds = db_for_setup
                .get_active_wird_dhikrs()
                .map(|w| w.len())
                .unwrap_or(0);
            sync_hud_window(&handle, &startup_settings.hud, startup_wirds);
            sync_tray_tooltip(&handle, &pipeline.status());

            // Stay quiet in tray on Windows boot when already onboarded (saves ~150 MB RAM!).
            if !started_from_autostart || !startup_settings.onboarded {
                show_main_window(&handle);
            }
            APP_READY.store(true, Ordering::SeqCst);

            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::Moved(pos) if window.label() == "hud" => {
                if HUD_PROGRAMMATIC_MOVE.load(Ordering::SeqCst) {
                    return;
                }
                let seq = HUD_MOVE_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
                let app_handle = window.app_handle().clone();
                let px = pos.x;
                let py = pos.y;
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(450));
                    if HUD_MOVE_SEQ.load(Ordering::SeqCst) != seq {
                        return;
                    }
                    let Some(hud_win) = app_handle.get_webview_window("hud") else {
                        return;
                    };
                    let monitor = hud_win
                        .current_monitor()
                        .ok()
                        .flatten()
                        .or_else(|| hud_win.primary_monitor().ok().flatten());
                    let (scale, monitor_name) = monitor
                        .map(|m| (m.scale_factor(), m.name().cloned()))
                        .unwrap_or((1.0, None));
                    let lx = (px as f64 / scale).round();
                    let ly = (py as f64 / scale).round();
                    let Some(state) = app_handle.try_state::<AppState>() else {
                        return;
                    };
                    if let Ok(mut settings) = state.db.get_settings() {
                        settings.hud.position = "custom".to_string();
                        settings.hud.monitor_name = monitor_name;
                        settings.hud.custom_x = Some(lx);
                        settings.hud.custom_y = Some(ly);
                        let _ = state.db.save_settings(&settings);
                        state.pipeline.set_hud_settings(settings.hud.clone());
                        let _ = app_handle.emit("tasbeeh://settings-updated", &settings);
                        let _ = app_handle.emit("tasbeeh://hud-config", &settings.hud);
                    }
                });
            }
            WindowEvent::CloseRequested { api, .. } => {
                if window.label() == "overlay" {
                    api.prevent_close();
                    dismiss_current_overlay(window.app_handle());
                    return;
                }
                if window.label() == "hud" {
                    api.prevent_close();
                    let _ = window.hide();
                    if let Some(state) = window.app_handle().try_state::<AppState>() {
                        if let Ok(mut settings) = state.db.get_settings() {
                            if settings.hud.enabled {
                                settings.hud.enabled = false;
                                let _ = state.db.save_settings(&settings);
                                state.pipeline.set_hud_settings(settings.hud.clone());
                                let _ = window.app_handle().emit("tasbeeh://settings-updated", &settings);
                            }
                        }
                    }
                    return;
                }
                let state = window.state::<AppState>();
                let minimize = state
                    .db
                    .get_settings()
                    .map(|s| s.minimize_to_tray)
                    .unwrap_or(true);
                if !minimize {
                    exit_app(window.app_handle());
                }
                // When minimize_to_tray is true, letting the main window destroy frees its WebView2 RAM
                // immediately while RunEvent::ExitRequested keeps the tray & audio engine running!
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_dashboard_snapshot,
            commands::get_pipeline_status,
            commands::get_settings,
            commands::save_settings,
            commands::update_hud_settings,
            commands::toggle_hud,
            commands::toggle_hud_collapse,
            commands::flip_hud_side,
            commands::lock_hud_current_position,
            commands::unlock_hud_position,
            commands::list_microphones,
            commands::start_listening,
            commands::pause_listening,
            commands::resume_listening,
            commands::stop_listening,
            commands::snooze_listening,
            commands::cancel_snooze,
            commands::increment_dhikr_manual,
            commands::create_wird_goal,
            commands::delete_wird_goal,
            commands::renew_wird_goal,
            commands::enroll_voice_profile,
            commands::clear_voice_profile,
            commands::get_next_reminder,
            commands::get_stats_report,
            commands::preview_reminder_overlay,
            commands::preview_celebration_overlay,
            commands::get_pending_overlay,
            commands::hide_overlay,
            commands::report_false_positive,
            commands::report_missed_dhikr,
            commands::get_feedback_storage_info,
            commands::clear_feedback_clips,
            commands::restore_wird_goal,
            commands::undo_last_count,
            commands::get_habits_report,
            commands::get_update_state,
            commands::check_for_updates,
            commands::install_update,
            commands::export_backup,
            commands::import_backup,
            commands::export_sync_bundle,
            commands::import_sync_bundle,
            commands::save_png_card,
            commands::list_queue_templates,
            commands::start_queue,
            commands::skip_queue_step,
            commands::stop_queue,
            commands::restore_default_wirds,
            commands::open_logs_folder,
            commands::open_issue_page,
            commands::show_main_window,
        ])
        .build(tauri::generate_context!())
        .expect("error while building TasbeehPlus");

    app.run(|_app_handle, event| {
        if let tauri::RunEvent::ExitRequested { api, .. } = event {
            if !EXPLICIT_EXIT.load(Ordering::SeqCst) {
                api.prevent_exit();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hud_stays_on_secondary_monitor_and_clamps_back_when_unplugged() {
        let primary = LogicalRect { left: 0.0, top: 0.0, right: 1920.0, bottom: 1040.0 };
        let secondary = LogicalRect { left: 1920.0, top: 0.0, right: 3840.0, bottom: 1040.0 };
        let monitors = vec![
            (Some("MAIN".into()), primary),
            (Some("SIDE".into()), secondary),
        ];

        let mut hud = HudSettings {
            position: "custom".into(),
            monitor_name: Some("SIDE".into()),
            custom_x: Some(2400.0),
            custom_y: Some(120.0),
            ..HudSettings::default()
        };
        assert_eq!(resolve_hud_position(&hud, 360.0, 200.0, &monitors, primary), (2400.0, 120.0));

        // When secondary monitor is unplugged, HUD safely clamps back onto primary.
        let single = vec![(Some("MAIN".into()), primary)];
        let (x, y) = resolve_hud_position(&hud, 360.0, 200.0, &single, primary);
        assert!(x >= primary.left && x + 360.0 <= primary.right);
        assert!(y >= primary.top && y + 200.0 <= primary.bottom);

        hud.position = "top-right".into();
        let (rx, ry) = resolve_hud_position(&hud, 360.0, 200.0, &monitors, primary);
        assert_eq!((rx, ry), (1920.0 - 360.0 - 16.0, 16.0));
    }
}
