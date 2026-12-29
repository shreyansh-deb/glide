use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewWindow};

pub const MENU_STATUS_ID: &str = "tray_status";
pub const MENU_OPEN_ID: &str = "tray_open";
pub const MENU_PAUSE_ID: &str = "tray_pause";
pub const MENU_RAILS_ID: &str = "tray_rails";
pub const MENU_ANCHOR_ID: &str = "tray_anchor";
pub const MENU_GLIDER_ID: &str = "tray_glider";
pub const MENU_QUIT_ID: &str = "tray_quit";

/// Shared handles to live-synced tray menu items.
pub struct TrayHandles {
    pub status_item: MenuItem<tauri::Wry>,
    pub pause_item: MenuItem<tauri::Wry>,
    pub rails_item: CheckMenuItem<tauri::Wry>,
    pub anchor_item: CheckMenuItem<tauri::Wry>,
    pub glider_item: CheckMenuItem<tauri::Wry>,
}

impl TrayHandles {
    pub fn update_status(&self, master_enabled: bool, matched_reason: Option<&str>) {
        let text = if !master_enabled {
            "Glide · Paused".to_string()
        } else if let Some(reason) = matched_reason {
            format!("Glide · {reason}")
        } else {
            "Glide · Active".to_string()
        };
        let _ = self.status_item.set_text(text);
        let pause_label = if master_enabled {
            "Pause Glide"
        } else {
            "Resume Glide"
        };
        let _ = self.pause_item.set_text(pause_label);
    }

    pub fn update_toggles(&self, rails: bool, anchor: bool, glider: bool) {
        let _ = self.rails_item.set_checked(rails);
        let _ = self.anchor_item.set_checked(anchor);
        let _ = self.glider_item.set_checked(glider);
    }
}

/// Shows, unminimizes, and focuses the main Glide window.
pub fn show_and_focus_main(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        #[cfg(target_os = "macos")]
        focus_macos_app(&win);
    }
}

#[cfg(target_os = "macos")]
fn focus_macos_app(_win: &WebviewWindow) {
    use std::ffi::{c_char, c_void};
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }
    unsafe {
        let cls = objc_getClass(b"NSApplication\0".as_ptr() as *const c_char);
        if cls.is_null() {
            return;
        }
        let get_app: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let app = get_app(cls, sel_registerName(b"sharedApplication\0".as_ptr() as _));
        if app.is_null() {
            return;
        }
        let activate: extern "C" fn(*mut c_void, *mut c_void, bool) =
            std::mem::transmute(objc_msgSend as *const c_void);
        activate(
            app,
            sel_registerName(b"activateIgnoringOtherApps:\0".as_ptr() as _),
            true,
        );
    }
}

/// Generates a crisp 32x32 anti-aliased RGBA trackpad icon (white alpha mask for macOS template).
fn build_tray_icon_rgba() -> Image<'static> {
    let size: u32 = 32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];

    let set_px = |buf: &mut [u8], x: u32, y: u32, alpha: f32| {
        if x >= size || y >= size {
            return;
        }
        let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        let idx = ((y * size + x) * 4) as usize;
        if a > buf[idx + 3] {
            buf[idx] = 255;
            buf[idx + 1] = 255;
            buf[idx + 2] = 255;
            buf[idx + 3] = a;
        }
    };

    // Signed distance to a rounded box representing the trackpad outline.
    let cx = 15.5_f32;
    let cy = 15.5_f32;
    let half_w = 11.5_f32;
    let half_h = 8.5_f32;
    let radius = 3.2_f32;

    for y in 0..size {
        for x in 0..size {
            let px = x as f32;
            let py = y as f32;
            let qx = (px - cx).abs() - (half_w - radius);
            let qy = (py - cy).abs() - (half_h - radius);
            let dist = qx.max(0.0).hypot(qy.max(0.0)) + qx.min(0.0).max(qy.min(0.0)) - radius;

            // Crisp 2.1px outer trackpad frame stroke
            let ring_alpha = (1.15 - (dist.abs() - 0.9).max(0.0)).clamp(0.0, 1.0);
            if ring_alpha > 0.0 {
                set_px(&mut rgba, x, y, ring_alpha);
            }

            // Left vertical Brightness rail bar
            let rail_dist_x = (px - 9.2).abs();
            if (11.5..=19.5).contains(&py) && rail_dist_x <= 1.4 {
                set_px(&mut rgba, x, y, (1.4 - rail_dist_x).clamp(0.0, 1.0));
            }

            // Active anchor/pointer contact dot
            let dot_dist = (px - 18.8).hypot(py - 15.5);
            if dot_dist <= 3.1 {
                set_px(&mut rgba, x, y, (3.1 - dot_dist).clamp(0.0, 1.0));
            }
        }
    }

    Image::new_owned(rgba, size, size)
}

/// Initializes the system tray / menu bar daemon icon and wires menu + click events.
pub fn setup_tray(
    app: &AppHandle,
    master_enabled: bool,
    rails_enabled: bool,
    anchor_enabled: bool,
    glider_enabled: bool,
    on_menu_action: impl Fn(&AppHandle, &str) + Send + Sync + 'static,
) -> Result<TrayHandles, tauri::Error> {
    let status_text = if master_enabled {
        "Glide · Active"
    } else {
        "Glide · Paused"
    };
    let pause_text = if master_enabled {
        "Pause Glide"
    } else {
        "Resume Glide"
    };

    let status_item = MenuItem::with_id(app, MENU_STATUS_ID, status_text, false, None::<&str>)?;
    let open_item = MenuItem::with_id(app, MENU_OPEN_ID, "Open Glide", true, None::<&str>)?;
    let pause_item = MenuItem::with_id(app, MENU_PAUSE_ID, pause_text, true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let rails_item = CheckMenuItem::with_id(
        app,
        MENU_RAILS_ID,
        "Edge rails",
        true,
        rails_enabled,
        None::<&str>,
    )?;
    let anchor_item = CheckMenuItem::with_id(
        app,
        MENU_ANCHOR_ID,
        "Anchor cursor",
        true,
        anchor_enabled,
        None::<&str>,
    )?;
    let glider_item = CheckMenuItem::with_id(
        app,
        MENU_GLIDER_ID,
        "App glider",
        true,
        glider_enabled,
        None::<&str>,
    )?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT_ID, "Quit Glide", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &status_item,
            &open_item,
            &pause_item,
            &sep1,
            &rails_item,
            &anchor_item,
            &glider_item,
            &sep2,
            &quit_item,
        ],
    )?;

    let icon = build_tray_icon_rgba();
    #[cfg(target_os = "macos")]
    let builder = TrayIconBuilder::with_id("glide-tray").icon_templated(icon);
    #[cfg(not(target_os = "macos"))]
    let builder = TrayIconBuilder::with_id("glide-tray").icon(icon);

    let builder = builder
        .tooltip("Glide — Spatial trackpad utility")
        .menu(&menu)
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_menu_event(move |app, event| {
            on_menu_action(app, event.id().as_ref());
        })
        .on_tray_icon_event(|tray, event| {
            if cfg!(not(target_os = "macos")) {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    show_and_focus_main(tray.app_handle());
                }
            }
        });

    builder.build(app)?;

    Ok(TrayHandles {
        status_item,
        pause_item,
        rails_item,
        anchor_item,
        glider_item,
    })
}
