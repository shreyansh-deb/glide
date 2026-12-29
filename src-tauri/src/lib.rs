use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use crossbeam_channel::{bounded, RecvTimeoutError, Sender};
use glide_engine::{
    create_frame_channel, AnchorCommand, AnchorConfig, AnchorEngine, AppEntry, DeviceInfo,
    EngineCommand, GliderCommand, GliderConfig, GliderEngine, GliderTelemetry, HudState,
    OsController, PermissionStatus, RailConfig, RailEngine, RailKind, RailPhase, RailTelemetry,
    TouchFrame, TrackpadBackend, ZoneConfig,
};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager, PhysicalPosition, RunEvent, State, WebviewWindow};

const TOUCH_FRAME_EVENT: &str = "glide://touch-frame";
const HUD_UPDATE_EVENT: &str = "glide://hud-update";
const RAIL_TELEMETRY_EVENT: &str = "glide://rail-telemetry";
const DETENT_TICK_EVENT: &str = "glide://detent-tick";
const ANCHOR_EVENT: &str = "glide://anchor-event";
const GLIDER_UPDATE_EVENT: &str = "glide://glider-update";
const GLIDER_TELEMETRY_EVENT: &str = "glide://glider-telemetry";
const HUD_APPEARANCE_EVENT: &str = "glide://hud-appearance";
const THEME_CHANGED_EVENT: &str = "glide://theme-changed";

/// Bounded non-blocking channel capacity (drop-oldest on producer overflow).
const CHANNEL_CAPACITY: usize = 4;
/// Maximum touch-frame emission rate to frontend (~120 Hz). Finger lifts bypass immediately.
const MIN_EMIT_INTERVAL: Duration = Duration::from_micros(8_000);
const HUD_HIDE_DELAY: Duration = Duration::from_millis(920);
const ANCHOR_HUD_HIDE_DELAY: Duration = Duration::from_millis(740);
const GLIDER_HIDE_DELAY: Duration = Duration::from_millis(240);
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
    zone_config: Arc<RwLock<ZoneConfig>>,
    rail_config: Arc<RwLock<RailConfig>>,
    anchor_config: Arc<RwLock<AnchorConfig>>,
    glider_config: Arc<RwLock<GliderConfig>>,
    master_enabled: Arc<AtomicBool>,
    haptics_enabled: Arc<AtomicBool>,
    preview_seq: Arc<AtomicU32>,
    stop_flag: Arc<AtomicBool>,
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
fn configure_overlay_window(win: &WebviewWindow, width_dip: f64, height_dip: f64, bottom_margin_dip: i32, level: isize) {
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
    if let Ok(backend) = state.backend.lock() {
        backend.update_zone_config(config);
    }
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
fn update_rail_config(config: RailConfig, state: State<'_, AppState>) -> Result<(), String> {
    config.validate()?;
    if let Ok(mut guard) = state.rail_config.write() {
        *guard = config;
    }
    if !config.enabled {
        state.os.set_cursor_frozen(false);
    }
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
fn update_anchor_config(config: AnchorConfig, state: State<'_, AppState>) -> Result<(), String> {
    config.validate()?;
    if let Ok(mut guard) = state.anchor_config.write() {
        *guard = config;
    }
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
fn update_glider_config(config: GliderConfig, state: State<'_, AppState>) -> Result<(), String> {
    config.validate()?;
    if let Ok(mut guard) = state.glider_config.write() {
        *guard = config;
    }
    if !config.enabled {
        state.os.set_cursor_frozen(false);
    }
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
fn set_master_enabled(enabled: bool, state: State<'_, AppState>) -> Result<(), String> {
    state.master_enabled.store(enabled, Ordering::Release);
    if !enabled {
        state.os.set_cursor_frozen(false);
    }
    Ok(())
}

#[tauri::command]
fn set_haptics_enabled(enabled: bool, state: State<'_, AppState>) {
    state.haptics_enabled.store(enabled, Ordering::Release);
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
fn sync_hud_appearance(app: tauri::AppHandle, theme: String) {
    let payload = ThemePayload { theme };
    let _ = app.emit_to("hud", HUD_APPEARANCE_EVENT, &payload);
    let _ = app.emit_to("hud", THEME_CHANGED_EVENT, &payload);
    let _ = app.emit_to("glider", THEME_CHANGED_EVENT, &payload);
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
    master_enabled: Arc<AtomicBool>,
    haptics_enabled: Arc<AtomicBool>,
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
                    cfg.enabled = cfg.enabled && master_on;
                    if cfg != rail_engine.config() {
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
                    acfg.enabled = acfg.enabled && master_on;
                    if acfg != anchor_engine.config() {
                        anchor_engine.set_config(acfg);
                    }
                }

                if let Ok(mut gcfg) = glider_config.try_read().map(|g| *g) {
                    gcfg.enabled = gcfg.enabled && master_on;
                    if gcfg != glider_engine.config() {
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

                    // 1. Bottom App Glider (suppressed only while an Edge Rail owns the touch).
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

                    // 2. Edge Slide Bars (suppressed while App Glider owns the touch).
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

                    // 3. Absolute Anchor -> Relative Glide (strictly yields to both Rails and Glider).
                    let r_tel = r_eng.telemetry();
                    let r_busy = matches!(r_tel.phase, RailPhase::Armed | RailPhase::Active);
                    let a_cmds = a_eng.process_frame(f, r_busy || g_busy, btn_down, cached_dims, &z_cfg);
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_zone_config = ZoneConfig::default();
    let shared_zone_config = Arc::new(RwLock::new(initial_zone_config));
    let shared_rail_config = Arc::new(RwLock::new(RailConfig::default()));
    let shared_anchor_config = Arc::new(RwLock::new(AnchorConfig::default()));
    let shared_glider_config = Arc::new(RwLock::new(GliderConfig::default()));
    let master_enabled = Arc::new(AtomicBool::new(true));
    let haptics_enabled = Arc::new(AtomicBool::new(true));
    let preview_seq = Arc::new(AtomicU32::new(0));
    let stop_flag = Arc::new(AtomicBool::new(false));
    let scalars = Arc::new(SharedScalars::new(0.5, 0.5));

    let backend = create_platform_backend(initial_zone_config);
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
        zone_config: Arc::clone(&shared_zone_config),
        rail_config: Arc::clone(&shared_rail_config),
        anchor_config: Arc::clone(&shared_anchor_config),
        glider_config: Arc::clone(&shared_glider_config),
        master_enabled: Arc::clone(&master_enabled),
        haptics_enabled: Arc::clone(&haptics_enabled),
        preview_seq,
        stop_flag: Arc::clone(&stop_flag),
    };

    let app = tauri::Builder::default()
        .manage(state)
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                configure_macos_main_webview(&window);
            }
            if let Some(hud) = app.get_webview_window("hud") {
                configure_overlay_window(&hud, 276.0, 72.0, HUD_BOTTOM_MARGIN_PX, 25);
            }
            if let Some(glider) = app.get_webview_window("glider") {
                configure_overlay_window(&glider, 780.0, 124.0, GLIDER_BOTTOM_MARGIN_PX, 101);
            }

            let (sink, rx) = create_frame_channel(CHANNEL_CAPACITY);
            let state = app.state::<AppState>();
            if let Ok(mut backend) = state.backend.lock() {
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
                Arc::clone(&state.master_enabled),
                Arc::clone(&state.haptics_enabled),
                Arc::clone(&state.stop_flag),
            );
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_device_info,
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

    app.run(|app_handle, event| {
        if matches!(event, RunEvent::ExitRequested { .. } | RunEvent::Exit) {
            let state = app_handle.state::<AppState>();
            state.stop_flag.store(true, Ordering::Release);
            state.os.set_cursor_frozen(false);
            let _ = state.os_tx.try_send(OsJob::Shutdown);
            state.os.shutdown();
            if let Ok(mut backend) = state.backend.lock() {
                backend.stop();
            };
        }
    });
}
