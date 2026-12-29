mod settings_store;
mod tray;

use std::path::PathBuf;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use crossbeam_channel::{bounded, RecvTimeoutError, Sender};
use glide_engine::{
    create_frame_channel, evaluate_exclusions, AnchorCommand, AnchorConfig, AnchorEngine,
    AppEntry, DeviceInfo, EffectivePauseState, EngineCommand, ExclusionConfig, ForegroundAppInfo,
    GlideSettings, GliderCommand, GliderConfig, GliderEngine, GliderTelemetry, HudState,
    OsController, PermissionStatus, RailConfig, RailEngine, RailKind, RailPhase, RailTelemetry,
    TouchFrame, TrackpadBackend, ZoneConfig, DEFAULT_PANIC_SHORTCUT,
};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager, PhysicalPosition, RunEvent, State, WebviewWindow, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt as AutostartExt};
use tauri_plugin_global_shortcut::{
    GlobalShortcutExt, Shortcut, ShortcutState,
};

use tray::TrayHandles;

const TOUCH_FRAME_EVENT: &str = "glide://touch-frame";
const HUD_UPDATE_EVENT: &str = "glide://hud-update";
const RAIL_TELEMETRY_EVENT: &str = "glide://rail-telemetry";
const DETENT_TICK_EVENT: &str = "glide://detent-tick";
const ANCHOR_EVENT: &str = "glide://anchor-event";
const GLIDER_UPDATE_EVENT: &str = "glide://glider-update";
const GLIDER_TELEMETRY_EVENT: &str = "glide://glider-telemetry";
const HUD_APPEARANCE_EVENT: &str = "glide://hud-appearance";
const THEME_CHANGED_EVENT: &str = "glide://theme-changed";
const RUNTIME_STATUS_EVENT: &str = "glide://runtime-status";
const PANIC_TOAST_EVENT: &str = "glide://panic-toast";

/// Bounded non-blocking channel capacity (drop-oldest on producer overflow).
const CHANNEL_CAPACITY: usize = 4;
/// Maximum touch-frame emission rate to frontend (~120 Hz). Finger lifts bypass immediately.
const MIN_EMIT_INTERVAL: Duration = Duration::from_micros(8_000);
const HUD_HIDE_DELAY: Duration = Duration::from_millis(920);
const ANCHOR_HUD_HIDE_DELAY: Duration = Duration::from_millis(740);
const PANIC_HUD_HIDE_DELAY: Duration = Duration::from_millis(1050);
const GLIDER_HIDE_DELAY: Duration = Duration::from_millis(240);
const FG_POLL_INTERVAL: Duration = Duration::from_millis(250);
const HUD_BOTTOM_MARGIN_PX: i32 = 92;
const GLIDER_BOTTOM_MARGIN_PX: i32 = 36;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DetentTickPayload {
    rail: RailKind,
    value_norm: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThemePayload {
    theme: String,
    #[serde(default)]
    accent_palette: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PanicToastPayload {
    paused: bool,
    shortcut: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActiveRuntimeStatus {
    pub foreground_app: Option<ForegroundAppInfo>,
    pub pause_state: EffectivePauseState,
    pub master_enabled: bool,
    pub panic_shortcut_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GliderUpdatePayload {
    visible: bool,
    apps: Vec<AppEntry>,
    selected_index: usize,
    pointer_norm: f32,
    cancel_hover: bool,
    committed_app_name: Option<String>,
    tick_seq: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GliderTelemetryPayload {
    #[serde(flatten)]
    base: GliderTelemetry,
    selected_app_name: Option<String>,
}

enum OsJob {
    SyncRail(RailKind),
    AdjustBrightness(f32),
    AdjustVolume(f32),
    TimelineSeek(i8),
    Haptic(RailKind),
    HapticAnchor,
    HapticConfirm,
    ActivateApp(u32),
    WarpCursor {
        target_x_norm: f32,
        target_y_norm: f32,
        edge_inset_px: f32,
        save_undo_snapshot: bool,
    },
    UndoLastWarp,
    Shutdown,
}

struct SharedScalars {
    brightness_bits: AtomicU32,
    volume_bits: AtomicU32,
}

impl SharedScalars {
    fn new(brightness: f32, volume: f32) -> Self {
        Self {
            brightness_bits: AtomicU32::new(brightness.clamp(0.0, 1.0).to_bits()),
            volume_bits: AtomicU32::new(volume.clamp(0.0, 1.0).to_bits()),
        }
    }

    fn brightness(&self) -> f32 {
        f32::from_bits(self.brightness_bits.load(Ordering::Acquire))
    }

    fn set_brightness(&self, v: f32) {
        self.brightness_bits
            .store(v.clamp(0.0, 1.0).to_bits(), Ordering::Release);
    }

    fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Acquire))
    }

    fn set_volume(&self, v: f32) {
        self.volume_bits
            .store(v.clamp(0.0, 1.0).to_bits(), Ordering::Release);
    }
}

struct AppState {
    backend: Mutex<Box<dyn TrackpadBackend>>,
    os: Arc<dyn OsController>,
    os_tx: Sender<OsJob>,
    settings_path: Mutex<Option<PathBuf>>,
    settings: Arc<RwLock<GlideSettings>>,
    zone_config: Arc<RwLock<ZoneConfig>>,
    rail_config: Arc<RwLock<RailConfig>>,
    anchor_config: Arc<RwLock<AnchorConfig>>,
    glider_config: Arc<RwLock<GliderConfig>>,
    exclusion_config: Arc<RwLock<ExclusionConfig>>,
    runtime_status: Arc<RwLock<ActiveRuntimeStatus>>,
    tray: Mutex<Option<TrayHandles>>,
    master_enabled: Arc<AtomicBool>,
    haptics_enabled: Arc<AtomicBool>,
    minimize_to_tray_on_close: Arc<AtomicBool>,
    quit_requested: Arc<AtomicBool>,
    panic_seq: Arc<AtomicU32>,
    preview_seq: Arc<AtomicU32>,
    stop_flag: Arc<AtomicBool>,
    panic_shortcut_error: Mutex<Option<String>>,
}

fn persist_settings(state: &AppState) {
    let path = state.settings_path.lock().ok().and_then(|g| g.clone());
    let Some(path) = path else {
        return;
    };
    let snapshot = state
        .settings
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    if let Err(err) = settings_store::save_settings(&path, &snapshot) {
        eprintln!("glide: failed to persist settings: {err}");
    }
}

fn sync_tray_and_emit(app: &tauri::AppHandle, state: &AppState) {
    let master_on = state.master_enabled.load(Ordering::Acquire);
    let r_on = state.rail_config.read().map(|g| g.enabled).unwrap_or(true);
    let a_on = state.anchor_config.read().map(|g| g.enabled).unwrap_or(true);
    let g_on = state.glider_config.read().map(|g| g.enabled).unwrap_or(true);
    let sc_err = state
        .panic_shortcut_error
        .lock()
        .ok()
        .and_then(|g| g.clone());

    let status = {
        let mut guard = state.runtime_status.write().unwrap_or_else(|e| e.into_inner());
        guard.master_enabled = master_on;
        guard.panic_shortcut_error = sc_err;
        guard.clone()
    };

    if let Ok(tray_guard) = state.tray.lock() {
        if let Some(ref handles) = *tray_guard {
            handles.update_status(master_on, status.pause_state.matched_reason.as_deref());
            handles.update_toggles(r_on, a_on, g_on);
        }
    }

    let _ = app.emit_to("main", RUNTIME_STATUS_EVENT, &status);
}

fn toggle_master_and_notify(app: &tauri::AppHandle, show_toast: bool) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let prev = state.master_enabled.load(Ordering::Acquire);
    let next = !prev;
    state.master_enabled.store(next, Ordering::Release);
    state.os.set_cursor_frozen(false);
    state.panic_seq.fetch_add(1, Ordering::AcqRel);

    if let Ok(mut s) = state.settings.write() {
        s.master_enabled = next;
    }
    persist_settings(&state);

    if !next {
        let hide_glider = GliderUpdatePayload {
            visible: false,
            apps: Vec::new(),
            selected_index: 0,
            pointer_norm: 0.5,
            cancel_hover: false,
            committed_app_name: None,
            tick_seq: 0,
        };
        let _ = app.emit_to("glider", GLIDER_UPDATE_EVENT, &hide_glider);
        if let Some(gwin) = app.get_webview_window("glider") {
            let _ = gwin.hide();
        }
    }

    sync_tray_and_emit(app, &state);

    if show_toast {
        let shortcut = state
            .settings
            .read()
            .map(|s| s.panic_shortcut.clone())
            .unwrap_or_else(|_| DEFAULT_PANIC_SHORTCUT.into());
        if let Some(hud) = app.get_webview_window("hud") {
            let _ = hud.show();
        }
        let _ = app.emit_to(
            "hud",
            PANIC_TOAST_EVENT,
            &PanicToastPayload {
                paused: !next,
                shortcut,
            },
        );
        let app_clone = app.clone();
        let seq = state.panic_seq.load(Ordering::Acquire);
        let seq_ref = Arc::clone(&state.panic_seq);
        thread::spawn(move || {
            thread::sleep(PANIC_HUD_HIDE_DELAY);
            if seq_ref.load(Ordering::Acquire) == seq {
                if let Some(hud) = app_clone.get_webview_window("hud") {
                    let _ = hud.hide();
                }
            }
        });
    }
}

fn create_platform_backend(initial_zone_config: ZoneConfig) -> Box<dyn TrackpadBackend> {
    #[cfg(target_os = "windows")]
    {
        Box::new(glide_platform_win::WindowsTrackpadBackend::new(
            initial_zone_config,
        ))
    }
    #[cfg(target_os = "macos")]
    {
        Box::new(glide_platform_mac::MacTrackpadBackend::new(
            initial_zone_config,
        ))
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        Box::new(glide_platform_win::WindowsTrackpadBackend::new(
            initial_zone_config,
        ))
    }
}

fn create_os_controller() -> Arc<dyn OsController> {
    #[cfg(target_os = "windows")]
    {
        Arc::new(glide_platform_win::WindowsOsController::new())
    }
    #[cfg(target_os = "macos")]
    {
        Arc::new(glide_platform_mac::MacOsController::new())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        Arc::new(glide_platform_win::WindowsOsController::new())
    }
}

/// Disables WKWebView pinch-magnification so multitouch trackpad tests never zoom Glide.
#[cfg(target_os = "macos")]
fn configure_macos_main_webview(window: &WebviewWindow) {
    use std::ffi::{c_char, c_void};

    extern "C" {
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    let _ = window.with_webview(|wv| unsafe {
        let wk_webview = wv.inner() as *mut c_void;
        if wk_webview.is_null() {
            return;
        }
        let sel = sel_registerName(b"setAllowsMagnification:\0".as_ptr() as *const c_char);
        let send_bool: extern "C" fn(*mut c_void, *mut c_void, bool) =
            std::mem::transmute(objc_msgSend as *const c_void);
        send_bool(wk_webview, sel, false);
    });
}

#[cfg(not(target_os = "macos"))]
fn configure_macos_main_webview(_window: &WebviewWindow) {}

/// Configures a click-through floating overlay window positioned bottom-center.
fn configure_overlay_window(
    win: &WebviewWindow,
    width_dip: f64,
    height_dip: f64,
    bottom_margin_dip: i32,
    level: isize,
) {
    let _ = win.set_ignore_cursor_events(true);
    let _ = win.set_always_on_top(true);

    if let Ok(Some(monitor)) = win.primary_monitor() {
        let scale = monitor.scale_factor();
        let mon_pos = monitor.position();
        let mon_size = monitor.size();
        let w = (width_dip * scale).round() as i32;
        let h = (height_dip * scale).round() as i32;
        let margin_px = (bottom_margin_dip as f64 * scale).round() as i32;
        let x = mon_pos.x + (mon_size.width as i32 - w) / 2;
        let y = (mon_pos.y + mon_size.height as i32 - h - margin_px).max(mon_pos.y + 16);
        let _ = win.set_position(PhysicalPosition::new(x, y));
    }

    #[cfg(target_os = "macos")]
    {
        use std::ffi::{c_char, c_void};

        extern "C" {
            fn sel_registerName(name: *const c_char) -> *mut c_void;
            fn objc_msgSend();
        }

        if let Ok(ns_win) = win.ns_window() {
            let win_ptr = ns_win as *mut c_void;
            if !win_ptr.is_null() {
                unsafe {
                    // CanJoinAllSpaces (1<<0) | Stationary (1<<4) | FullScreenAuxiliary (1<<8)
                    let behavior: usize = (1 << 0) | (1 << 4) | (1 << 8);
                    let sel_behavior =
                        sel_registerName(b"setCollectionBehavior:\0".as_ptr() as *const c_char);
                    let send_usize: extern "C" fn(*mut c_void, *mut c_void, usize) =
                        std::mem::transmute(objc_msgSend as *const c_void);
                    send_usize(win_ptr, sel_behavior, behavior);

                    let sel_level = sel_registerName(b"setLevel:\0".as_ptr() as *const c_char);
                    let send_isize: extern "C" fn(*mut c_void, *mut c_void, isize) =
                        std::mem::transmute(objc_msgSend as *const c_void);
                    send_isize(win_ptr, sel_level, level);

                    let sel_shadow =
                        sel_registerName(b"setHasShadow:\0".as_ptr() as *const c_char);
                    let send_bool: extern "C" fn(*mut c_void, *mut c_void, bool) =
                        std::mem::transmute(objc_msgSend as *const c_void);
                    send_bool(win_ptr, sel_shadow, false);

                    let sel_ignores =
                        sel_registerName(b"setIgnoresMouseEvents:\0".as_ptr() as *const c_char);
                    send_bool(win_ptr, sel_ignores, true);
                }
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = level;
    }
}

fn apply_all_settings_to_state(app: &tauri::AppHandle, state: &AppState, next: GlideSettings) {
    let clean = next.sanitized();

    if let Ok(mut g) = state.zone_config.write() {
        *g = clean.zone_config;
    }
    if let Ok(backend) = state.backend.lock() {
        backend.update_zone_config(clean.zone_config);
    }
    if let Ok(mut g) = state.rail_config.write() {
        *g = clean.rail_config;
    }
    if let Ok(mut g) = state.anchor_config.write() {
        *g = clean.anchor_config;
    }
    if let Ok(mut g) = state.glider_config.write() {
        *g = clean.glider_config;
    }
    if let Ok(mut g) = state.exclusion_config.write() {
        *g = clean.exclusion_config.clone();
    }

    state
        .master_enabled
        .store(clean.master_enabled, Ordering::Release);
    state
        .haptics_enabled
        .store(clean.haptics_enabled, Ordering::Release);
    state
        .minimize_to_tray_on_close
        .store(clean.minimize_to_tray_on_close, Ordering::Release);

    if let Ok(mut s) = state.settings.write() {
        *s = clean.clone();
    }
    persist_settings(state);

    let theme_payload = ThemePayload {
        theme: clean.theme.clone(),
        accent_palette: clean.accent_palette.clone(),
    };
    let _ = app.emit_to("hud", HUD_APPEARANCE_EVENT, &theme_payload);
    let _ = app.emit_to("hud", THEME_CHANGED_EVENT, &theme_payload);
    let _ = app.emit_to("glider", THEME_CHANGED_EVENT, &theme_payload);

    // Immediately re-evaluate exclusions against cached foreground app.
    let fg = state
        .runtime_status
        .read()
        .ok()
        .and_then(|st| st.foreground_app.clone());
    let pause_state = evaluate_exclusions(&clean.exclusion_config, fg.as_ref());
    if let Ok(mut rt) = state.runtime_status.write() {
        rt.pause_state = pause_state;
    }
    sync_tray_and_emit(app, state);
}

#[tauri::command]
fn get_device_info(state: State<'_, AppState>) -> DeviceInfo {
    match state.backend.lock() {
        Ok(backend) => backend.device_info(),
        Err(_) => DeviceInfo {
            connected: false,
            device_name: "Backend lock error".into(),
            dimensions_mm: glide_engine::PadDimensionsMm::default(),
            max_contacts: 0,
            backend: "unavailable".into(),
            diagnostic_hint: Some("Failed to lock trackpad backend state.".into()),
        },
    }
}

#[tauri::command]
fn get_all_settings(state: State<'_, AppState>) -> GlideSettings {
    state
        .settings
        .read()
        .map(|g| g.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn get_active_pause_state(state: State<'_, AppState>) -> ActiveRuntimeStatus {
    state
        .runtime_status
        .read()
        .map(|g| g.clone())
        .unwrap_or(ActiveRuntimeStatus {
            foreground_app: None,
            pause_state: EffectivePauseState::default(),
            master_enabled: state.master_enabled.load(Ordering::Acquire),
            panic_shortcut_error: None,
        })
}

#[tauri::command]
fn update_exclusion_config(
    config: ExclusionConfig,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let clean = config.sanitized();
    if let Ok(mut guard) = state.exclusion_config.write() {
        *guard = clean.clone();
    }
    if let Ok(mut s) = state.settings.write() {
        s.exclusion_config = clean.clone();
    }
    persist_settings(&state);

    let fg = state
        .runtime_status
        .read()
        .ok()
        .and_then(|st| st.foreground_app.clone());
    let pause_state = evaluate_exclusions(&clean, fg.as_ref());
    if let Ok(mut rt) = state.runtime_status.write() {
        rt.pause_state = pause_state;
    }
    sync_tray_and_emit(&app, &state);
    Ok(())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn update_system_prefs(
    theme: String,
    accent_palette: Option<String>,
    audio_profile: String,
    haptics_enabled: bool,
    minimize_to_tray_on_close: bool,
    launch_at_login: bool,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let prev_launch = state
        .settings
        .read()
        .map(|s| s.launch_at_login)
        .unwrap_or(false);

    let updated = {
        let mut s = state
            .settings
            .read()
            .map(|g| g.clone())
            .unwrap_or_default();
        s.theme = theme;
        if let Some(accent) = accent_palette {
            s.accent_palette = accent;
        }
        s.audio_profile = audio_profile;
        s.haptics_enabled = haptics_enabled;
        s.minimize_to_tray_on_close = minimize_to_tray_on_close;
        s.launch_at_login = launch_at_login;
        s.sanitized()
    };

    state
        .haptics_enabled
        .store(updated.haptics_enabled, Ordering::Release);
    state
        .minimize_to_tray_on_close
        .store(updated.minimize_to_tray_on_close, Ordering::Release);

    if let Ok(mut g) = state.settings.write() {
        *g = updated.clone();
    }
    persist_settings(&state);

    // Only modify OS login items when the user explicitly toggles the preference.
    if launch_at_login != prev_launch {
        let autostart = app.autolaunch();
        let res = if launch_at_login {
            autostart.enable()
        } else {
            autostart.disable()
        };
        if let Err(err) = res {
            eprintln!("glide: autostart update failed: {err}");
        }
    }

    let payload = ThemePayload {
        theme: updated.theme,
        accent_palette: updated.accent_palette,
    };
    let _ = app.emit_to("hud", HUD_APPEARANCE_EVENT, &payload);
    let _ = app.emit_to("hud", THEME_CHANGED_EVENT, &payload);
    let _ = app.emit_to("glider", THEME_CHANGED_EVENT, &payload);
    Ok(())
}

#[tauri::command]
fn reset_all_settings(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<GlideSettings, String> {
    let defaults = GlideSettings::default();
    apply_all_settings_to_state(&app, &state, defaults.clone());
    Ok(defaults)
}

#[tauri::command]
fn export_settings_json(state: State<'_, AppState>) -> Result<String, String> {
    let snapshot = state
        .settings
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    serde_json::to_string_pretty(&snapshot)
        .map_err(|e| format!("failed to export settings JSON: {e}"))
}

#[tauri::command]
fn import_settings_json(
    json: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<GlideSettings, String> {
    let parsed: GlideSettings = serde_json::from_str(&json)
        .map_err(|e| format!("invalid settings JSON: {e}"))?;
    let clean = parsed.sanitized();
    apply_all_settings_to_state(&app, &state, clean.clone());
    Ok(clean)
}

#[tauri::command]
fn get_zone_config(state: State<'_, AppState>) -> ZoneConfig {
    state
        .zone_config
        .read()
        .map(|cfg| *cfg)
        .unwrap_or_default()
}

#[tauri::command]
fn update_zone_config(config: ZoneConfig, state: State<'_, AppState>) -> Result<(), String> {
    let dims = state
        .backend
        .lock()
        .map(|b| b.device_info().dimensions_mm)
        .unwrap_or_default();

    config.validate(dims)?;

    if let Ok(mut guard) = state.zone_config.write() {
        *guard = config;
    }
    if let Ok(mut s) = state.settings.write() {
        s.zone_config = config;
    }
    if let Ok(backend) = state.backend.lock() {
        backend.update_zone_config(config);
    }
    persist_settings(&state);
    Ok(())
}

#[tauri::command]
fn get_rail_config(state: State<'_, AppState>) -> RailConfig {
    state
        .rail_config
        .read()
        .map(|cfg| *cfg)
        .unwrap_or_default()
}

#[tauri::command]
fn update_rail_config(
    config: RailConfig,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    config.validate()?;
    if let Ok(mut guard) = state.rail_config.write() {
        *guard = config;
    }
    if let Ok(mut s) = state.settings.write() {
        s.rail_config = config;
    }
    if !config.enabled {
        state.os.set_cursor_frozen(false);
    }
    persist_settings(&state);
    sync_tray_and_emit(&app, &state);
    Ok(())
}

#[tauri::command]
fn get_anchor_config(state: State<'_, AppState>) -> AnchorConfig {
    state
        .anchor_config
        .read()
        .map(|cfg| *cfg)
        .unwrap_or_default()
}

#[tauri::command]
fn update_anchor_config(
    config: AnchorConfig,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    config.validate()?;
    if let Ok(mut guard) = state.anchor_config.write() {
        *guard = config;
    }
    if let Ok(mut s) = state.settings.write() {
        s.anchor_config = config;
    }
    persist_settings(&state);
    sync_tray_and_emit(&app, &state);
    Ok(())
}

#[tauri::command]
fn get_glider_config(state: State<'_, AppState>) -> GliderConfig {
    state
        .glider_config
        .read()
        .map(|cfg| *cfg)
        .unwrap_or_default()
}

#[tauri::command]
fn update_glider_config(
    config: GliderConfig,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    config.validate()?;
    if let Ok(mut guard) = state.glider_config.write() {
        *guard = config;
    }
    if let Ok(mut s) = state.settings.write() {
        s.glider_config = config;
    }
    if !config.enabled {
        state.os.set_cursor_frozen(false);
    }
    persist_settings(&state);
    sync_tray_and_emit(&app, &state);
    Ok(())
}

#[tauri::command]
fn get_running_apps(state: State<'_, AppState>) -> Vec<AppEntry> {
    state.os.list_running_apps()
}

#[tauri::command]
fn preview_glider_window(visible: bool, app: tauri::AppHandle, state: State<'_, AppState>) {
    let seq = state.preview_seq.fetch_add(1, Ordering::AcqRel) + 1;
    let Some(win) = app.get_webview_window("glider") else {
        return;
    };

    if !visible {
        let payload = GliderUpdatePayload {
            visible: false,
            apps: Vec::new(),
            selected_index: 0,
            pointer_norm: 0.5,
            cancel_hover: false,
            committed_app_name: None,
            tick_seq: 0,
        };
        let _ = app.emit_to("glider", GLIDER_UPDATE_EVENT, &payload);
        let win_clone = win.clone();
        thread::spawn(move || {
            thread::sleep(GLIDER_HIDE_DELAY);
            let _ = win_clone.hide();
        });
        return;
    }

    let apps = state.os.list_running_apps();
    let active_idx = apps.iter().position(|a| a.is_active).unwrap_or(0);
    let ptr = if apps.is_empty() {
        0.5
    } else {
        (active_idx as f32 + 0.5) / apps.len() as f32
    };
    let _ = win.show();
    let payload = GliderUpdatePayload {
        visible: true,
        apps,
        selected_index: active_idx,
        pointer_norm: ptr,
        cancel_hover: false,
        committed_app_name: None,
        tick_seq: seq as u64,
    };
    let _ = app.emit_to("glider", GLIDER_UPDATE_EVENT, &payload);

    let seq_ref = Arc::clone(&state.preview_seq);
    let app_clone = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(2500));
        if seq_ref.load(Ordering::Acquire) != seq {
            return;
        }
        let hide_payload = GliderUpdatePayload {
            visible: false,
            apps: Vec::new(),
            selected_index: 0,
            pointer_norm: ptr,
            cancel_hover: false,
            committed_app_name: None,
            tick_seq: seq as u64,
        };
        let _ = app_clone.emit_to("glider", GLIDER_UPDATE_EVENT, &hide_payload);
        thread::sleep(GLIDER_HIDE_DELAY);
        if seq_ref.load(Ordering::Acquire) == seq {
            let _ = win.hide();
        }
    });
}

#[tauri::command]
fn get_master_enabled(state: State<'_, AppState>) -> bool {
    state.master_enabled.load(Ordering::Acquire)
}

#[tauri::command]
fn set_master_enabled(
    enabled: bool,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.master_enabled.store(enabled, Ordering::Release);
    if !enabled {
        state.os.set_cursor_frozen(false);
        state.panic_seq.fetch_add(1, Ordering::AcqRel);
    }
    if let Ok(mut s) = state.settings.write() {
        s.master_enabled = enabled;
    }
    persist_settings(&state);
    sync_tray_and_emit(&app, &state);
    Ok(())
}

#[tauri::command]
fn set_haptics_enabled(enabled: bool, state: State<'_, AppState>) {
    state.haptics_enabled.store(enabled, Ordering::Release);
    if let Ok(mut s) = state.settings.write() {
        s.haptics_enabled = enabled;
    }
    persist_settings(&state);
}

#[tauri::command]
fn get_permission_status(state: State<'_, AppState>) -> PermissionStatus {
    state.os.permission_status()
}

#[tauri::command]
fn request_accessibility_permission(state: State<'_, AppState>) -> PermissionStatus {
    state.os.request_accessibility_permission();
    state.os.permission_status()
}

#[tauri::command]
fn sync_hud_appearance(
    app: tauri::AppHandle,
    theme: String,
    accent_palette: Option<String>,
    state: State<'_, AppState>,
) {
    let accent = accent_palette.unwrap_or_else(|| {
        state
            .settings
            .read()
            .map(|s| s.accent_palette.clone())
            .unwrap_or_else(|_| "orion".into())
    });
    let payload = ThemePayload {
        theme,
        accent_palette: accent,
    };
    let _ = app.emit_to("hud", HUD_APPEARANCE_EVENT, &payload);
    let _ = app.emit_to("hud", THEME_CHANGED_EVENT, &payload);
    let _ = app.emit_to("glider", THEME_CHANGED_EVENT, &payload);
}

fn spawn_foreground_watcher(
    app_handle: tauri::AppHandle,
    os: Arc<dyn OsController>,
    exclusion_config: Arc<RwLock<ExclusionConfig>>,
    runtime_status: Arc<RwLock<ActiveRuntimeStatus>>,
    stop_flag: Arc<AtomicBool>,
) {
    let _ = thread::Builder::new()
        .name("glide-fg-watcher".into())
        .spawn(move || {
            let mut last_fg: Option<ForegroundAppInfo> = None;
            let mut last_pause = EffectivePauseState::default();

            while !stop_flag.load(Ordering::Acquire) {
                let fg = os.foreground_app();
                let excl = exclusion_config
                    .read()
                    .map(|g| g.clone())
                    .unwrap_or_default();
                let pause_state = evaluate_exclusions(&excl, fg.as_ref());

                if fg != last_fg || pause_state != last_pause {
                    last_fg = fg.clone();
                    last_pause = pause_state.clone();

                    if let Ok(mut rt) = runtime_status.write() {
                        rt.foreground_app = fg;
                        rt.pause_state = pause_state;
                    }
                    if let Some(state) = app_handle.try_state::<AppState>() {
                        sync_tray_and_emit(&app_handle, &state);
                    }
                }
                thread::sleep(FG_POLL_INTERVAL);
            }
        });
}

fn spawn_os_worker(os: Arc<dyn OsController>, scalars: Arc<SharedScalars>) -> Sender<OsJob> {
    let (tx, rx) = bounded::<OsJob>(64);
    let _ = thread::Builder::new()
        .name("glide-os-worker".into())
        .spawn(move || {
            if let Some(b) = os.get_brightness() {
                scalars.set_brightness(b);
            }
            if let Some(v) = os.get_volume() {
                scalars.set_volume(v);
            }

            while let Ok(job) = rx.recv() {
                match job {
                    OsJob::SyncRail(RailKind::Brightness) => {
                        if let Some(b) = os.get_brightness() {
                            scalars.set_brightness(b);
                        }
                    }
                    OsJob::SyncRail(RailKind::Volume) => {
                        if let Some(v) = os.get_volume() {
                            scalars.set_volume(v);
                        }
                    }
                    OsJob::SyncRail(RailKind::Timeline) => {}
                    OsJob::AdjustBrightness(delta) => {
                        if let Some(next) = os.adjust_brightness_delta(delta) {
                            scalars.set_brightness(next);
                        }
                    }
                    OsJob::AdjustVolume(delta) => {
                        if let Some(next) = os.adjust_volume_delta(delta) {
                            scalars.set_volume(next);
                        }
                    }
                    OsJob::TimelineSeek(dir) => os.timeline_seek_step(dir),
                    OsJob::Haptic(rail) => os.haptic_detent(rail),
                    OsJob::HapticAnchor => os.haptic_anchor_pulse(),
                    OsJob::HapticConfirm => os.haptic_confirm_pulse(),
                    OsJob::ActivateApp(pid) => {
                        let _ = os.activate_app(pid);
                    }
                    OsJob::WarpCursor {
                        target_x_norm,
                        target_y_norm,
                        edge_inset_px,
                        save_undo_snapshot,
                    } => {
                        os.warp_cursor(
                            target_x_norm,
                            target_y_norm,
                            edge_inset_px,
                            save_undo_snapshot,
                        );
                    }
                    OsJob::UndoLastWarp => os.undo_last_warp(),
                    OsJob::Shutdown => break,
                }
            }
        });
    tx
}

#[allow(clippy::too_many_arguments)]
fn spawn_telemetry_forwarder(
    app_handle: tauri::AppHandle,
    rx: glide_engine::FrameReceiver,
    os: Arc<dyn OsController>,
    os_tx: Sender<OsJob>,
    scalars: Arc<SharedScalars>,
    zone_config: Arc<RwLock<ZoneConfig>>,
    rail_config: Arc<RwLock<RailConfig>>,
    anchor_config: Arc<RwLock<AnchorConfig>>,
    glider_config: Arc<RwLock<GliderConfig>>,
    runtime_status: Arc<RwLock<ActiveRuntimeStatus>>,
    master_enabled: Arc<AtomicBool>,
    haptics_enabled: Arc<AtomicBool>,
    panic_seq: Arc<AtomicU32>,
    stop_flag: Arc<AtomicBool>,
) {
    let _ = thread::Builder::new()
        .name("glide-telemetry-bridge".into())
        .spawn(move || {
            let epoch = Instant::now();
            let mut last_emit = Instant::now() - MIN_EMIT_INTERVAL;
            let mut last_had_contacts = false;
            let mut pending: Option<TouchFrame> = None;

            let initial_rail_cfg = rail_config.read().map(|g| *g).unwrap_or_default();
            let initial_anchor_cfg = anchor_config.read().map(|g| *g).unwrap_or_default();
            let initial_glider_cfg = glider_config.read().map(|g| *g).unwrap_or_default();

            let mut rail_engine = RailEngine::new(initial_rail_cfg);
            let mut anchor_engine = AnchorEngine::new(initial_anchor_cfg);
            let mut glider_engine = GliderEngine::new(initial_glider_cfg);

            let mut last_rail_telemetry = rail_engine.telemetry();
            let mut last_glider_telemetry = glider_engine.telemetry();
            let mut last_panic_seq = panic_seq.load(Ordering::Acquire);
            let mut rail_frozen = false;
            let mut glider_frozen = false;
            let mut active_glider_apps: Vec<AppEntry> = Vec::new();
            let mut glider_tick_seq: u64 = 0;

            let mut last_hud_state = HudState {
                visible: false,
                rail: RailKind::Volume,
                value_norm: scalars.volume(),
                label: "Volume".into(),
                steps: 0,
                detent_seq: 0,
            };
            let mut hud_window_visible = false;
            let mut hud_hide_at: Option<Instant> = None;
            let mut glider_window_visible = false;
            let mut glider_hide_at: Option<Instant> = None;
            let mut cached_dims = glide_engine::PadDimensionsMm::default();
            let mut last_dims_check = Instant::now() - Duration::from_secs(5);

            let sync_freeze = |rf: bool, gf: bool| {
                os.set_cursor_frozen(rf || gf);
            };

            let dispatch_rail_cmds = |cmds: Vec<EngineCommand>,
                                      rail_frozen: &mut bool,
                                      glider_frozen: bool,
                                      last_hud_state: &mut HudState,
                                      hud_window_visible: &mut bool,
                                      hud_hide_at: &mut Option<Instant>| {
                for cmd in cmds {
                    match cmd {
                        EngineCommand::SetCursorFrozen(frozen) => {
                            *rail_frozen = frozen;
                            sync_freeze(*rail_frozen, glider_frozen);
                        }
                        EngineCommand::AdjustBrightnessDelta(d) => {
                            let _ = os_tx.try_send(OsJob::AdjustBrightness(d));
                        }
                        EngineCommand::AdjustVolumeDelta(d) => {
                            let _ = os_tx.try_send(OsJob::AdjustVolume(d));
                        }
                        EngineCommand::TimelineSeekStep { direction, .. } => {
                            let _ = os_tx.try_send(OsJob::TimelineSeek(direction));
                        }
                        EngineCommand::HapticDetent(rail) => {
                            if haptics_enabled.load(Ordering::Acquire) {
                                let _ = os_tx.try_send(OsJob::Haptic(rail));
                            }
                            let value_norm = match rail {
                                RailKind::Brightness => scalars.brightness(),
                                RailKind::Volume => scalars.volume(),
                                RailKind::Timeline => 0.55,
                            };
                            let _ = app_handle.emit_to(
                                "main",
                                DETENT_TICK_EVENT,
                                &DetentTickPayload { rail, value_norm },
                            );
                        }
                        EngineCommand::HudUpdate(mut hud) => {
                            match hud.rail {
                                RailKind::Brightness => hud.value_norm = scalars.brightness(),
                                RailKind::Volume => hud.value_norm = scalars.volume(),
                                RailKind::Timeline => {}
                            }
                            *hud_hide_at = None;
                            if !*hud_window_visible {
                                if let Some(win) = app_handle.get_webview_window("hud") {
                                    let _ = win.show();
                                    *hud_window_visible = true;
                                }
                            }
                            *last_hud_state = hud.clone();
                            let _ = app_handle.emit_to("hud", HUD_UPDATE_EVENT, &hud);
                        }
                        EngineCommand::HudHide => {
                            let mut hide = last_hud_state.clone();
                            hide.visible = false;
                            let _ = app_handle.emit_to("hud", HUD_UPDATE_EVENT, &hide);
                            *hud_hide_at = Some(Instant::now() + HUD_HIDE_DELAY);
                        }
                    }
                }
            };

            let dispatch_glider_cmds = |cmds: Vec<GliderCommand>,
                                        g_eng: &mut GliderEngine,
                                        glider_frozen: &mut bool,
                                        rail_frozen: bool,
                                        active_apps: &mut Vec<AppEntry>,
                                        tick_seq: &mut u64,
                                        glider_window_visible: &mut bool,
                                        glider_hide_at: &mut Option<Instant>| {
                for cmd in cmds {
                    match cmd {
                        GliderCommand::SetCursorFrozen(frozen) => {
                            *glider_frozen = frozen;
                            sync_freeze(rail_frozen, *glider_frozen);
                        }
                        GliderCommand::OpenGlider { pointer_norm } => {
                            *active_apps = os.list_running_apps();
                            let initial_idx = g_eng.set_app_count(active_apps.len(), pointer_norm);
                            *glider_hide_at = None;
                            if !*glider_window_visible {
                                if let Some(win) = app_handle.get_webview_window("glider") {
                                    let _ = win.show();
                                    *glider_window_visible = true;
                                }
                            }
                            let payload = GliderUpdatePayload {
                                visible: true,
                                apps: active_apps.clone(),
                                selected_index: initial_idx,
                                pointer_norm,
                                cancel_hover: false,
                                committed_app_name: None,
                                tick_seq: *tick_seq,
                            };
                            let _ = app_handle.emit_to("glider", GLIDER_UPDATE_EVENT, &payload);
                        }
                        GliderCommand::UpdateSelection {
                            selected_index,
                            pointer_norm,
                            cancel_hover,
                        } => {
                            let payload = GliderUpdatePayload {
                                visible: true,
                                apps: active_apps.clone(),
                                selected_index,
                                pointer_norm,
                                cancel_hover,
                                committed_app_name: None,
                                tick_seq: *tick_seq,
                            };
                            let _ = app_handle.emit_to("glider", GLIDER_UPDATE_EVENT, &payload);
                        }
                        GliderCommand::HapticItemTick => {
                            *tick_seq = tick_seq.wrapping_add(1);
                            if haptics_enabled.load(Ordering::Acquire) {
                                let _ = os_tx.try_send(OsJob::Haptic(RailKind::Timeline));
                            }
                            let norm = if active_apps.len() <= 1 {
                                0.5
                            } else {
                                (g_eng.telemetry().selected_index as f32)
                                    / ((active_apps.len() - 1) as f32)
                            };
                            let _ = app_handle.emit_to(
                                "main",
                                DETENT_TICK_EVENT,
                                &DetentTickPayload {
                                    rail: RailKind::Timeline,
                                    value_norm: norm.clamp(0.0, 1.0),
                                },
                            );
                        }
                        GliderCommand::CommitApp { selected_index } => {
                            let committed = active_apps.get(selected_index).cloned();
                            if let Some(ref app) = committed {
                                let _ = os_tx.try_send(OsJob::ActivateApp(app.pid));
                                if haptics_enabled.load(Ordering::Acquire) {
                                    let _ = os_tx.try_send(OsJob::HapticConfirm);
                                }
                            }
                            let payload = GliderUpdatePayload {
                                visible: false,
                                apps: active_apps.clone(),
                                selected_index,
                                pointer_norm: 0.0,
                                cancel_hover: false,
                                committed_app_name: committed.map(|a| a.name),
                                tick_seq: *tick_seq,
                            };
                            let _ = app_handle.emit_to("glider", GLIDER_UPDATE_EVENT, &payload);
                            *glider_hide_at = Some(Instant::now() + GLIDER_HIDE_DELAY);
                        }
                        GliderCommand::CancelGlider => {
                            let payload = GliderUpdatePayload {
                                visible: false,
                                apps: active_apps.clone(),
                                selected_index: 0,
                                pointer_norm: 0.0,
                                cancel_hover: true,
                                committed_app_name: None,
                                tick_seq: *tick_seq,
                            };
                            let _ = app_handle.emit_to("glider", GLIDER_UPDATE_EVENT, &payload);
                            *glider_hide_at = Some(Instant::now() + GLIDER_HIDE_DELAY);
                        }
                    }
                }
            };

            let dispatch_anchor_cmds = |cmds: Vec<AnchorCommand>,
                                        show_indicator: bool,
                                        overlay_busy: bool,
                                        hud_window_visible: &mut bool,
                                        hud_hide_at: &mut Option<Instant>| {
                for cmd in cmds {
                    match cmd {
                        AnchorCommand::WarpCursor {
                            target_x_norm,
                            target_y_norm,
                            edge_inset_px,
                            save_undo_snapshot,
                            ..
                        } => {
                            let _ = os_tx.try_send(OsJob::WarpCursor {
                                target_x_norm,
                                target_y_norm,
                                edge_inset_px,
                                save_undo_snapshot,
                            });
                        }
                        AnchorCommand::UndoLastWarp => {
                            let _ = os_tx.try_send(OsJob::UndoLastWarp);
                        }
                        AnchorCommand::HapticAnchorPulse => {
                            if haptics_enabled.load(Ordering::Acquire) {
                                let _ = os_tx.try_send(OsJob::HapticAnchor);
                            }
                        }
                        AnchorCommand::AnchorVisualEvent(ev) => {
                            let _ = app_handle.emit_to("main", ANCHOR_EVENT, &ev);
                            if show_indicator && !overlay_busy {
                                if !*hud_window_visible {
                                    if let Some(win) = app_handle.get_webview_window("hud") {
                                        let _ = win.show();
                                        *hud_window_visible = true;
                                    }
                                }
                                let _ = app_handle.emit_to("hud", ANCHOR_EVENT, &ev);
                                *hud_hide_at = Some(Instant::now() + ANCHOR_HUD_HIDE_DELAY);
                            }
                        }
                    }
                }
            };

            let emit_glider_telemetry = |tel: GliderTelemetry, apps: &[AppEntry]| {
                let selected_app_name = if tel.phase == glide_engine::GliderPhase::Active {
                    apps.get(tel.selected_index).map(|a| a.name.clone())
                } else {
                    None
                };
                let _ = app_handle.emit_to(
                    "main",
                    GLIDER_TELEMETRY_EVENT,
                    &GliderTelemetryPayload {
                        base: tel,
                        selected_app_name,
                    },
                );
            };

            while !stop_flag.load(Ordering::Acquire) {
                let master_on = master_enabled.load(Ordering::Acquire);
                let pause_state = runtime_status
                    .try_read()
                    .map(|g| g.pause_state.clone())
                    .unwrap_or_default();

                // Immediate emergency reset whenever panic shortcut or master toggle fires.
                let cur_panic = panic_seq.load(Ordering::Acquire);
                if cur_panic != last_panic_seq {
                    last_panic_seq = cur_panic;
                    let rc = rail_engine.force_cancel();
                    if !rc.is_empty() {
                        dispatch_rail_cmds(
                            rc,
                            &mut rail_frozen,
                            glider_frozen,
                            &mut last_hud_state,
                            &mut hud_window_visible,
                            &mut hud_hide_at,
                        );
                    }
                    let gc = glider_engine.force_cancel();
                    if !gc.is_empty() {
                        dispatch_glider_cmds(
                            gc,
                            &mut glider_engine,
                            &mut glider_frozen,
                            rail_frozen,
                            &mut active_glider_apps,
                            &mut glider_tick_seq,
                            &mut glider_window_visible,
                            &mut glider_hide_at,
                        );
                    }
                    anchor_engine.reset();
                    rail_frozen = false;
                    glider_frozen = false;
                    os.set_cursor_frozen(false);
                }

                if last_dims_check.elapsed() >= Duration::from_secs(1) {
                    last_dims_check = Instant::now();
                    if let Some(state) = app_handle.try_state::<AppState>() {
                        if let Ok(backend) = state.backend.lock() {
                            cached_dims = backend.device_info().dimensions_mm;
                        }
                    }
                }

                let z_cfg = zone_config.try_read().map(|g| *g).unwrap_or_default();

                if let Ok(mut cfg) = rail_config.try_read().map(|g| *g) {
                    cfg.enabled = cfg.enabled && master_on && !pause_state.rails_paused;
                    if cfg != rail_engine.config() {
                        if !cfg.enabled {
                            let cancel = rail_engine.force_cancel();
                            dispatch_rail_cmds(
                                cancel,
                                &mut rail_frozen,
                                glider_frozen,
                                &mut last_hud_state,
                                &mut hud_window_visible,
                                &mut hud_hide_at,
                            );
                        }
                        let cmds = rail_engine.set_config(cfg);
                        dispatch_rail_cmds(
                            cmds,
                            &mut rail_frozen,
                            glider_frozen,
                            &mut last_hud_state,
                            &mut hud_window_visible,
                            &mut hud_hide_at,
                        );
                    }
                }

                if let Ok(mut acfg) = anchor_config.try_read().map(|g| *g) {
                    acfg.enabled = acfg.enabled && master_on && !pause_state.anchor_paused;
                    if acfg != anchor_engine.config() {
                        if !acfg.enabled {
                            anchor_engine.reset();
                        }
                        anchor_engine.set_config(acfg);
                    }
                }

                if let Ok(mut gcfg) = glider_config.try_read().map(|g| *g) {
                    gcfg.enabled = gcfg.enabled && master_on && !pause_state.glider_paused;
                    if gcfg != glider_engine.config() {
                        if !gcfg.enabled {
                            let cancel = glider_engine.force_cancel();
                            dispatch_glider_cmds(
                                cancel,
                                &mut glider_engine,
                                &mut glider_frozen,
                                rail_frozen,
                                &mut active_glider_apps,
                                &mut glider_tick_seq,
                                &mut glider_window_visible,
                                &mut glider_hide_at,
                            );
                        }
                        let cmds = glider_engine.set_config(gcfg);
                        dispatch_glider_cmds(
                            cmds,
                            &mut glider_engine,
                            &mut glider_frozen,
                            rail_frozen,
                            &mut active_glider_apps,
                            &mut glider_tick_seq,
                            &mut glider_window_visible,
                            &mut glider_hide_at,
                        );
                    }
                }

                if let Some(deadline) = hud_hide_at {
                    if Instant::now() >= deadline {
                        if let Some(win) = app_handle.get_webview_window("hud") {
                            let _ = win.hide();
                        }
                        hud_window_visible = false;
                        hud_hide_at = None;
                    }
                }

                if let Some(deadline) = glider_hide_at {
                    if Instant::now() >= deadline {
                        if let Some(win) = app_handle.get_webview_window("glider") {
                            let _ = win.hide();
                        }
                        glider_window_visible = false;
                        glider_hide_at = None;
                    }
                }

                let frame = match pending.take() {
                    Some(f) => f,
                    None => match rx.recv_timeout(Duration::from_millis(16)) {
                        Ok(f) => f,
                        Err(RecvTimeoutError::Timeout) => {
                            let now_ms = epoch.elapsed().as_millis() as u64;
                            let r_wd = rail_engine.check_watchdog(now_ms);
                            if !r_wd.is_empty() {
                                dispatch_rail_cmds(
                                    r_wd,
                                    &mut rail_frozen,
                                    glider_frozen,
                                    &mut last_hud_state,
                                    &mut hud_window_visible,
                                    &mut hud_hide_at,
                                );
                            }
                            let g_wd = glider_engine.check_watchdog(now_ms);
                            if !g_wd.is_empty() {
                                dispatch_glider_cmds(
                                    g_wd,
                                    &mut glider_engine,
                                    &mut glider_frozen,
                                    rail_frozen,
                                    &mut active_glider_apps,
                                    &mut glider_tick_seq,
                                    &mut glider_window_visible,
                                    &mut glider_hide_at,
                                );
                            }
                            let r_tel = rail_engine.telemetry();
                            let g_tel = glider_engine.telemetry();
                            let busy = matches!(r_tel.phase, RailPhase::Armed | RailPhase::Active)
                                || glider_engine.is_busy();
                            let acmds = anchor_engine.poll_confirm(
                                now_ms,
                                busy,
                                os.is_any_mouse_button_down(),
                                cached_dims,
                                &z_cfg,
                            );
                            if !acmds.is_empty() {
                                dispatch_anchor_cmds(
                                    acmds,
                                    anchor_engine.config().show_warp_indicator,
                                    r_tel.phase == RailPhase::Active || glider_engine.is_busy(),
                                    &mut hud_window_visible,
                                    &mut hud_hide_at,
                                );
                            }
                            if r_tel != last_rail_telemetry {
                                last_rail_telemetry = r_tel;
                                let _ = app_handle.emit_to("main", RAIL_TELEMETRY_EVENT, &r_tel);
                            }
                            if g_tel != last_glider_telemetry {
                                last_glider_telemetry = g_tel;
                                emit_glider_telemetry(g_tel, &active_glider_apps);
                            }
                            continue;
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    },
                };

                let mut latest = frame;
                let mut saw_zero_lift = latest.contacts.is_empty() && last_had_contacts;

                let process_one = |f: &TouchFrame,
                                   r_eng: &mut RailEngine,
                                   g_eng: &mut GliderEngine,
                                   a_eng: &mut AnchorEngine,
                                   rail_frozen: &mut bool,
                                   glider_frozen: &mut bool,
                                   active_apps: &mut Vec<AppEntry>,
                                   tick_seq: &mut u64,
                                   prev_r_tel: &mut RailTelemetry,
                                   prev_g_tel: &mut GliderTelemetry,
                                   last_hud_state: &mut HudState,
                                   hud_window_visible: &mut bool,
                                   hud_hide_at: &mut Option<Instant>,
                                   glider_window_visible: &mut bool,
                                   glider_hide_at: &mut Option<Instant>| {
                    let btn_down = os.is_any_mouse_button_down();
                    let r_was_busy =
                        matches!(r_eng.telemetry().phase, RailPhase::Armed | RailPhase::Active);

                    let g_cmds = g_eng.process_frame(f, r_was_busy, btn_down, cached_dims, &z_cfg);
                    if !g_cmds.is_empty() {
                        dispatch_glider_cmds(
                            g_cmds,
                            g_eng,
                            glider_frozen,
                            *rail_frozen,
                            active_apps,
                            tick_seq,
                            glider_window_visible,
                            glider_hide_at,
                        );
                    }
                    let g_tel = g_eng.telemetry();
                    let g_busy = g_eng.is_busy();

                    if !g_busy {
                        let prev_phase = r_eng.telemetry().phase;
                        r_eng.sync_rail_value(RailKind::Brightness, scalars.brightness());
                        r_eng.sync_rail_value(RailKind::Volume, scalars.volume());
                        let r_cmds = r_eng.process_frame(f);
                        let r_tel = r_eng.telemetry();
                        if prev_phase == RailPhase::Idle && r_tel.phase == RailPhase::Armed {
                            if let Some(rail) = r_tel.rail {
                                let _ = os_tx.try_send(OsJob::SyncRail(rail));
                            }
                        }
                        if !r_cmds.is_empty() {
                            dispatch_rail_cmds(
                                r_cmds,
                                rail_frozen,
                                *glider_frozen,
                                last_hud_state,
                                hud_window_visible,
                                hud_hide_at,
                            );
                        }
                        if r_tel != *prev_r_tel {
                            *prev_r_tel = r_tel;
                            let _ = app_handle.emit_to("main", RAIL_TELEMETRY_EVENT, &r_tel);
                        }
                    }

                    if g_tel != *prev_g_tel {
                        *prev_g_tel = g_tel;
                        emit_glider_telemetry(g_tel, active_apps);
                    }

                    let r_tel = r_eng.telemetry();
                    let r_busy = matches!(r_tel.phase, RailPhase::Armed | RailPhase::Active);
                    let a_cmds =
                        a_eng.process_frame(f, r_busy || g_busy, btn_down, cached_dims, &z_cfg);
                    if !a_cmds.is_empty() {
                        dispatch_anchor_cmds(
                            a_cmds,
                            a_eng.config().show_warp_indicator,
                            r_tel.phase == RailPhase::Active || g_busy,
                            hud_window_visible,
                            hud_hide_at,
                        );
                    }
                };

                process_one(
                    &latest,
                    &mut rail_engine,
                    &mut glider_engine,
                    &mut anchor_engine,
                    &mut rail_frozen,
                    &mut glider_frozen,
                    &mut active_glider_apps,
                    &mut glider_tick_seq,
                    &mut last_rail_telemetry,
                    &mut last_glider_telemetry,
                    &mut last_hud_state,
                    &mut hud_window_visible,
                    &mut hud_hide_at,
                    &mut glider_window_visible,
                    &mut glider_hide_at,
                );

                while let Ok(newer) = rx.try_recv() {
                    if newer.contacts.is_empty()
                        && (!latest.contacts.is_empty() || last_had_contacts)
                    {
                        saw_zero_lift = true;
                    }
                    latest = newer;
                    process_one(
                        &latest,
                        &mut rail_engine,
                        &mut glider_engine,
                        &mut anchor_engine,
                        &mut rail_frozen,
                        &mut glider_frozen,
                        &mut active_glider_apps,
                        &mut glider_tick_seq,
                        &mut last_rail_telemetry,
                        &mut last_glider_telemetry,
                        &mut last_hud_state,
                        &mut hud_window_visible,
                        &mut hud_hide_at,
                        &mut glider_window_visible,
                        &mut glider_hide_at,
                    );
                }

                let now = Instant::now();
                let elapsed = now.saturating_duration_since(last_emit);
                if saw_zero_lift || elapsed >= MIN_EMIT_INTERVAL {
                    last_had_contacts = !latest.contacts.is_empty();
                    last_emit = now;
                    let _ = app_handle.emit_to("main", TOUCH_FRAME_EVENT, &latest);
                } else {
                    pending = Some(latest);
                    let wait = MIN_EMIT_INTERVAL.saturating_sub(elapsed);
                    if !wait.is_zero() {
                        thread::sleep(wait);
                    }
                }
            }

            os.set_cursor_frozen(false);
        });
}

fn handle_tray_menu(app: &tauri::AppHandle, id: &str) {
    match id {
        tray::MENU_OPEN_ID => tray::show_and_focus_main(app),
        tray::MENU_PAUSE_ID => toggle_master_and_notify(app, false),
        tray::MENU_RAILS_ID => {
            if let Some(state) = app.try_state::<AppState>() {
                let mut next = state.rail_config.read().map(|g| *g).unwrap_or_default();
                next.enabled = !next.enabled;
                if let Ok(mut g) = state.rail_config.write() {
                    *g = next;
                }
                if let Ok(mut s) = state.settings.write() {
                    s.rail_config = next;
                }
                if !next.enabled {
                    state.os.set_cursor_frozen(false);
                }
                persist_settings(&state);
                sync_tray_and_emit(app, &state);
            }
        }
        tray::MENU_ANCHOR_ID => {
            if let Some(state) = app.try_state::<AppState>() {
                let mut next = state.anchor_config.read().map(|g| *g).unwrap_or_default();
                next.enabled = !next.enabled;
                if let Ok(mut g) = state.anchor_config.write() {
                    *g = next;
                }
                if let Ok(mut s) = state.settings.write() {
                    s.anchor_config = next;
                }
                persist_settings(&state);
                sync_tray_and_emit(app, &state);
            }
        }
        tray::MENU_GLIDER_ID => {
            if let Some(state) = app.try_state::<AppState>() {
                let mut next = state.glider_config.read().map(|g| *g).unwrap_or_default();
                next.enabled = !next.enabled;
                if let Ok(mut g) = state.glider_config.write() {
                    *g = next;
                }
                if let Ok(mut s) = state.settings.write() {
                    s.glider_config = next;
                }
                if !next.enabled {
                    state.os.set_cursor_frozen(false);
                }
                persist_settings(&state);
                sync_tray_and_emit(app, &state);
            }
        }
        tray::MENU_QUIT_ID => {
            if let Some(state) = app.try_state::<AppState>() {
                state.quit_requested.store(true, Ordering::Release);
                state.stop_flag.store(true, Ordering::Release);
                state.os.set_cursor_frozen(false);
            }
            app.exit(0);
        }
        _ => {}
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let default_settings = GlideSettings::default();
    let shared_settings = Arc::new(RwLock::new(default_settings.clone()));
    let shared_zone_config = Arc::new(RwLock::new(default_settings.zone_config));
    let shared_rail_config = Arc::new(RwLock::new(default_settings.rail_config));
    let shared_anchor_config = Arc::new(RwLock::new(default_settings.anchor_config));
    let shared_glider_config = Arc::new(RwLock::new(default_settings.glider_config));
    let shared_exclusion_config = Arc::new(RwLock::new(default_settings.exclusion_config));
    let runtime_status = Arc::new(RwLock::new(ActiveRuntimeStatus {
        foreground_app: None,
        pause_state: EffectivePauseState::default(),
        master_enabled: default_settings.master_enabled,
        panic_shortcut_error: None,
    }));
    let master_enabled = Arc::new(AtomicBool::new(default_settings.master_enabled));
    let haptics_enabled = Arc::new(AtomicBool::new(default_settings.haptics_enabled));
    let minimize_to_tray_on_close =
        Arc::new(AtomicBool::new(default_settings.minimize_to_tray_on_close));
    let quit_requested = Arc::new(AtomicBool::new(false));
    let panic_seq = Arc::new(AtomicU32::new(0));
    let preview_seq = Arc::new(AtomicU32::new(0));
    let stop_flag = Arc::new(AtomicBool::new(false));
    let scalars = Arc::new(SharedScalars::new(0.5, 0.5));

    let backend = create_platform_backend(default_settings.zone_config);
    let os = create_os_controller();
    let os_tx = spawn_os_worker(Arc::clone(&os), Arc::clone(&scalars));

    // Pre-warm 64x64 PNG app icons in the background so first glider swipe is instant.
    let prewarm_os = Arc::clone(&os);
    let _ = thread::Builder::new()
        .name("glide-icon-prewarm".into())
        .spawn(move || {
            prewarm_os.prewarm_app_icons();
        });

    let state = AppState {
        backend: Mutex::new(backend),
        os: Arc::clone(&os),
        os_tx: os_tx.clone(),
        settings_path: Mutex::new(None),
        settings: Arc::clone(&shared_settings),
        zone_config: Arc::clone(&shared_zone_config),
        rail_config: Arc::clone(&shared_rail_config),
        anchor_config: Arc::clone(&shared_anchor_config),
        glider_config: Arc::clone(&shared_glider_config),
        exclusion_config: Arc::clone(&shared_exclusion_config),
        runtime_status: Arc::clone(&runtime_status),
        tray: Mutex::new(None),
        master_enabled: Arc::clone(&master_enabled),
        haptics_enabled: Arc::clone(&haptics_enabled),
        minimize_to_tray_on_close: Arc::clone(&minimize_to_tray_on_close),
        quit_requested: Arc::clone(&quit_requested),
        panic_seq: Arc::clone(&panic_seq),
        preview_seq,
        stop_flag: Arc::clone(&stop_flag),
        panic_shortcut_error: Mutex::new(None),
    };

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_and_focus_main(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        toggle_master_and_notify(app, true);
                    }
                })
                .build(),
        )
        .manage(state)
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    let state = window.app_handle().state::<AppState>();
                    let quit = state.quit_requested.load(Ordering::Acquire);
                    let hide_to_tray = state.minimize_to_tray_on_close.load(Ordering::Acquire);
                    if !quit && hide_to_tray {
                        api.prevent_close();
                        let _ = window.hide();
                    } else {
                        state.quit_requested.store(true, Ordering::Release);
                    }
                }
            }
        })
        .setup(|app| {
            let state = app.state::<AppState>();

            // 1. Load & hydrate persisted settings.json BEFORE starting the touch loop.
            let loaded = match settings_store::settings_path(app.handle()) {
                Ok(path) => {
                    let cfg = settings_store::load_settings(&path);
                    if let Ok(mut p) = state.settings_path.lock() {
                        *p = Some(path);
                    }
                    cfg
                }
                Err(err) => {
                    eprintln!("glide: settings path unavailable: {err}");
                    GlideSettings::default()
                }
            };

            if let Ok(mut g) = state.settings.write() {
                *g = loaded.clone();
            }
            if let Ok(mut g) = state.zone_config.write() {
                *g = loaded.zone_config;
            }
            if let Ok(mut g) = state.rail_config.write() {
                *g = loaded.rail_config;
            }
            if let Ok(mut g) = state.anchor_config.write() {
                *g = loaded.anchor_config;
            }
            if let Ok(mut g) = state.glider_config.write() {
                *g = loaded.glider_config;
            }
            if let Ok(mut g) = state.exclusion_config.write() {
                *g = loaded.exclusion_config.clone();
            }
            state
                .master_enabled
                .store(loaded.master_enabled, Ordering::Release);
            state
                .haptics_enabled
                .store(loaded.haptics_enabled, Ordering::Release);
            state
                .minimize_to_tray_on_close
                .store(loaded.minimize_to_tray_on_close, Ordering::Release);

            if let Ok(mut rt) = state.runtime_status.write() {
                rt.master_enabled = loaded.master_enabled;
            }

            // 2. Configure native windows.
            if let Some(window) = app.get_webview_window("main") {
                configure_macos_main_webview(&window);
            }
            if let Some(hud) = app.get_webview_window("hud") {
                configure_overlay_window(&hud, 276.0, 72.0, HUD_BOTTOM_MARGIN_PX, 25);
            }
            if let Some(glider) = app.get_webview_window("glider") {
                configure_overlay_window(&glider, 780.0, 124.0, GLIDER_BOTTOM_MARGIN_PX, 101);
            }

            // 3. Setup menu bar / system tray daemon icon.
            match tray::setup_tray(
                app.handle(),
                loaded.master_enabled,
                loaded.rail_config.enabled,
                loaded.anchor_config.enabled,
                loaded.glider_config.enabled,
                handle_tray_menu,
            ) {
                Ok(handles) => {
                    if let Ok(mut slot) = state.tray.lock() {
                        *slot = Some(handles);
                    }
                }
                Err(err) => eprintln!("glide: failed to create tray icon: {err}"),
            }

            // 4. Register global emergency panic shortcut gracefully.
            let shortcut_str = if loaded.panic_shortcut.trim().is_empty() {
                DEFAULT_PANIC_SHORTCUT
            } else {
                loaded.panic_shortcut.as_str()
            };
            match Shortcut::from_str(shortcut_str) {
                Ok(sc) => {
                    if let Err(err) = app.global_shortcut().register(sc) {
                        let msg = format!("Shortcut {shortcut_str} unavailable: {err}");
                        eprintln!("glide: {msg}");
                        if let Ok(mut slot) = state.panic_shortcut_error.lock() {
                            *slot = Some(msg);
                        }
                    }
                }
                Err(err) => {
                    let msg = format!("Invalid shortcut {shortcut_str}: {err}");
                    eprintln!("glide: {msg}");
                    if let Ok(mut slot) = state.panic_shortcut_error.lock() {
                        *slot = Some(msg);
                    }
                }
            }

            // 5. Start foreground app exclusion watcher (250 ms polling off touch thread).
            spawn_foreground_watcher(
                app.handle().clone(),
                Arc::clone(&state.os),
                Arc::clone(&state.exclusion_config),
                Arc::clone(&state.runtime_status),
                Arc::clone(&state.stop_flag),
            );

            // 6. Start multitouch backend with hydrated zone config.
            let (sink, rx) = create_frame_channel(CHANNEL_CAPACITY);
            if let Ok(mut backend) = state.backend.lock() {
                backend.update_zone_config(loaded.zone_config);
                if let Err(err) = backend.start(sink) {
                    eprintln!("glide: backend start error: {err}");
                }
            }

            spawn_telemetry_forwarder(
                app.handle().clone(),
                rx,
                Arc::clone(&state.os),
                state.os_tx.clone(),
                scalars,
                Arc::clone(&state.zone_config),
                Arc::clone(&state.rail_config),
                Arc::clone(&state.anchor_config),
                Arc::clone(&state.glider_config),
                Arc::clone(&state.runtime_status),
                Arc::clone(&state.master_enabled),
                Arc::clone(&state.haptics_enabled),
                Arc::clone(&state.panic_seq),
                Arc::clone(&state.stop_flag),
            );
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_device_info,
            get_all_settings,
            get_active_pause_state,
            update_exclusion_config,
            update_system_prefs,
            reset_all_settings,
            export_settings_json,
            import_settings_json,
            get_zone_config,
            update_zone_config,
            get_rail_config,
            update_rail_config,
            get_anchor_config,
            update_anchor_config,
            get_glider_config,
            update_glider_config,
            get_running_apps,
            preview_glider_window,
            get_master_enabled,
            set_master_enabled,
            set_haptics_enabled,
            get_permission_status,
            request_accessibility_permission,
            sync_hud_appearance,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Glide application");

    app.run(|app_handle, event| match event {
        RunEvent::ExitRequested { api, code, .. } => {
            let state = app_handle.state::<AppState>();
            let quit = state.quit_requested.load(Ordering::Acquire);
            let hide_to_tray = state.minimize_to_tray_on_close.load(Ordering::Acquire);
            if !quit && code.is_none() && hide_to_tray {
                api.prevent_exit();
                return;
            }
            state.stop_flag.store(true, Ordering::Release);
            state.os.set_cursor_frozen(false);
            let _ = state.os_tx.try_send(OsJob::Shutdown);
            state.os.shutdown();
            if let Ok(mut backend) = state.backend.lock() {
                backend.stop();
            };
        }
        RunEvent::Exit => {
            let state = app_handle.state::<AppState>();
            state.stop_flag.store(true, Ordering::Release);
            state.os.set_cursor_frozen(false);
            let _ = state.os_tx.try_send(OsJob::Shutdown);
            state.os.shutdown();
            if let Ok(mut backend) = state.backend.lock() {
                backend.stop();
            };
        }
        _ => {}
    });
}
