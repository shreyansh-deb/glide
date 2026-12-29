//! Windows OS action controller: `WH_MOUSE_LL` cursor freeze, CoreAudio
//! `IAudioEndpointVolume` system volume, `SendInput` timeline seek arrows,
//! and a graceful DDC/stub brightness adapter.

#[cfg(target_os = "windows")]
mod win32 {
    use std::collections::HashSet;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread::{self, JoinHandle};

    use glide_engine::{
        AppEntry, ForegroundAppInfo, OsController, PermissionStatus, RailKind,
    };
    use windows::core::{w, BOOL, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
        KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_LBUTTON, VK_LEFT, VK_RBUTTON, VK_RIGHT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
        EnumWindows, GetCursorPos, GetDesktopWindow, GetForegroundWindow, GetMessageW,
        GetShellWindow, GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, PostQuitMessage,
        RegisterClassExW, SetCursorPos, SetForegroundWindow, SetWindowsHookExW, ShowWindow,
        TranslateMessage, UnhookWindowsHookEx, GWL_EXSTYLE, HWND_MESSAGE, MSG, SW_RESTORE,
        WH_MOUSE_LL, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_DESTROY, WM_MOUSEMOVE,
        WNDCLASSEXW, WS_EX_TOOLWINDOW,
    };

    static HOOK_CURSOR_FROZEN: AtomicBool = AtomicBool::new(false);

    unsafe extern "system" fn mouse_hook_proc(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code >= 0
            && wparam.0 as u32 == WM_MOUSEMOVE
            && HOOK_CURSOR_FROZEN.load(Ordering::Acquire)
        {
            return LRESULT(1);
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    unsafe extern "system" fn hook_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    fn with_endpoint_volume<T>(f: impl FnOnce(&IAudioEndpointVolume) -> Option<T>) -> Option<T> {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let should_uninit = hr.is_ok();
            let result = (|| {
                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
                let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
                let endpoint: IAudioEndpointVolume =
                    device.Activate(CLSCTX_ALL, None).ok()?;
                f(&endpoint)
            })();
            if should_uninit {
                CoUninitialize();
            }
            result
        }
    }

    /// Windows 10/11 OS controller implementing [`OsController`].
    pub struct WindowsOsController {
        cursor_frozen: Arc<AtomicBool>,
        shutdown_hwnd: Arc<AtomicIsize>,
        hook_thread: Mutex<Option<JoinHandle<()>>>,
        brightness_cache: Mutex<f32>,
        last_pre_warp_pos: Mutex<Option<(i32, i32)>>,
    }

    impl Default for WindowsOsController {
        fn default() -> Self {
            Self::new()
        }
    }

    impl WindowsOsController {
        pub fn new() -> Self {
            let ctrl = Self {
                cursor_frozen: Arc::new(AtomicBool::new(false)),
                shutdown_hwnd: Arc::new(AtomicIsize::new(0)),
                hook_thread: Mutex::new(None),
                brightness_cache: Mutex::new(0.5),
                last_pre_warp_pos: Mutex::new(None),
            };
            ctrl.start_hook_thread();
            ctrl
        }

        fn start_hook_thread(&self) {
            let Ok(mut slot) = self.hook_thread.lock() else {
                return;
            };
            if slot.is_some() {
                return;
            }
            let hwnd_slot = Arc::clone(&self.shutdown_hwnd);
            let spawned = thread::Builder::new()
                .name("glide-mouse-hook".into())
                .spawn(move || unsafe {
                    let h_instance: HINSTANCE = match GetModuleHandleW(None) {
                        Ok(h) => h.into(),
                        Err(_) => return,
                    };
                    let class_name = w!("GlideMouseHookMsgWindow");
                    let wc = WNDCLASSEXW {
                        cbSize: size_of::<WNDCLASSEXW>() as u32,
                        lpfnWndProc: Some(hook_wnd_proc),
                        hInstance: h_instance,
                        lpszClassName: class_name,
                        ..Default::default()
                    };
                    let _ = RegisterClassExW(&wc);

                    let Ok(hwnd) = CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        class_name,
                        w!("GlideHookSink"),
                        WINDOW_STYLE(0),
                        0,
                        0,
                        0,
                        0,
                        Some(HWND_MESSAGE),
                        None,
                        Some(h_instance),
                        None,
                    ) else {
                        return;
                    };
                    hwnd_slot.store(hwnd.0 as isize, Ordering::Release);

                    let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), None, 0).ok();
                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    if let Some(h) = hook {
                        let _ = UnhookWindowsHookEx(h);
                    }
                    hwnd_slot.store(0, Ordering::Release);
                });

            if let Ok(handle) = spawned {
                *slot = Some(handle);
            }
        }
    }

    impl OsController for WindowsOsController {
        fn set_cursor_frozen(&self, frozen: bool) {
            self.cursor_frozen.store(frozen, Ordering::Release);
            HOOK_CURSOR_FROZEN.store(frozen, Ordering::Release);
        }

        fn is_cursor_frozen(&self) -> bool {
            self.cursor_frozen.load(Ordering::Acquire)
        }

        fn get_brightness(&self) -> Option<f32> {
            // DDC/CI / WMI monitor brightness integration is a Phase 2b Windows refinement.
            self.brightness_cache.lock().ok().map(|v| *v)
        }

        fn adjust_brightness_delta(&self, delta: f32) -> Option<f32> {
            let mut v = self.brightness_cache.lock().ok()?;
            *v = (*v + delta).clamp(0.0, 1.0);
            Some(*v)
        }

        fn get_volume(&self) -> Option<f32> {
            with_endpoint_volume(|ep| unsafe {
                ep.GetMasterVolumeLevelScalar().ok().map(|v| v.clamp(0.0, 1.0))
            })
        }

        fn adjust_volume_delta(&self, delta: f32) -> Option<f32> {
            with_endpoint_volume(|ep| unsafe {
                let current = ep.GetMasterVolumeLevelScalar().ok()?;
                let next = (current + delta).clamp(0.0, 1.0);
                ep.SetMasterVolumeLevelScalar(next, std::ptr::null()).ok()?;
                Some(next)
            })
        }

        fn timeline_seek_step(&self, direction: i8) {
            if direction == 0 {
                return;
            }
            let vk = if direction > 0 { VK_RIGHT } else { VK_LEFT };
            let inputs = [
                INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: vk,
                            wScan: 0,
                            dwFlags: KEYBD_EVENT_FLAGS(0),
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                },
                INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: vk,
                            wScan: 0,
                            dwFlags: KEYEVENTF_KEYUP,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                },
            ];
            unsafe {
                let _ = SendInput(&inputs, size_of::<INPUT>() as i32);
            }
        }

        fn haptic_detent(&self, _rail: RailKind) {
            // Windows laptops generally lack programmatic trackpad haptics (audio ticks handle feedback).
        }

        fn haptic_anchor_pulse(&self) {}

        fn haptic_confirm_pulse(&self) {}

        fn list_running_apps(&self) -> Vec<AppEntry> {
            struct CollectCtx {
                apps: Vec<AppEntry>,
                seen_pids: HashSet<u32>,
                fg_pid: u32,
            }

            unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
                let ctx = &mut *(lparam.0 as *mut CollectCtx);
                if !IsWindowVisible(hwnd).as_bool() {
                    return BOOL(1);
                }
                let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
                    return BOOL(1);
                }
                let mut cloaked: u32 = 0;
                if DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_CLOAKED,
                    (&mut cloaked as *mut u32) as *mut c_void,
                    size_of::<u32>() as u32,
                )
                .is_ok()
                    && cloaked != 0
                {
                    return BOOL(1);
                }
                let title_len = GetWindowTextLengthW(hwnd);
                if title_len <= 0 {
                    return BOOL(1);
                }
                let mut pid: u32 = 0;
                let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if pid == 0 || !ctx.seen_pids.insert(pid) {
                    return BOOL(1);
                }
                let mut buf = vec![0u16; (title_len + 1) as usize];
                let copied = GetWindowTextW(hwnd, &mut buf);
                if copied <= 0 {
                    return BOOL(1);
                }
                let name = String::from_utf16_lossy(&buf[..copied as usize]);
                ctx.apps.push(AppEntry {
                    id: format!("hwnd:{}:pid:{pid}", hwnd.0 as isize),
                    name,
                    pid,
                    is_active: pid == ctx.fg_pid,
                    icon_png_base64: None,
                });
                BOOL(1)
            }

            let mut fg_pid: u32 = 0;
            unsafe {
                let fg = GetForegroundWindow();
                if !fg.0.is_null() {
                    let _ = GetWindowThreadProcessId(fg, Some(&mut fg_pid));
                }
                let mut ctx = CollectCtx {
                    apps: Vec::new(),
                    seen_pids: HashSet::new(),
                    fg_pid,
                };
                let _ = EnumWindows(Some(enum_cb), LPARAM((&mut ctx as *mut CollectCtx) as isize));
                ctx.apps.sort_by_key(|a| a.pid);
                ctx.apps
            }
        }

        fn prewarm_app_icons(&self) {}

        fn activate_app(&self, pid: u32) -> Result<(), String> {
            struct FindCtx {
                target_pid: u32,
                found: Option<HWND>,
            }

            unsafe extern "system" fn find_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
                let ctx = &mut *(lparam.0 as *mut FindCtx);
                if !IsWindowVisible(hwnd).as_bool() {
                    return BOOL(1);
                }
                let mut win_pid: u32 = 0;
                let _ = GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
                if win_pid == ctx.target_pid {
                    ctx.found = Some(hwnd);
                    return BOOL(0);
                }
                BOOL(1)
            }

            let mut ctx = FindCtx {
                target_pid: pid,
                found: None,
            };
            unsafe {
                let _ = EnumWindows(Some(find_cb), LPARAM((&mut ctx as *mut FindCtx) as isize));
                if let Some(hwnd) = ctx.found {
                    if IsIconic(hwnd).as_bool() {
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(hwnd);
                    Ok(())
                } else {
                    Err(format!("window for pid {pid} not found"))
                }
            }
        }

        fn foreground_app(&self) -> Option<ForegroundAppInfo> {
            unsafe {
                let hwnd = GetForegroundWindow();
                if hwnd.0.is_null() {
                    return None;
                }
                let desktop = GetDesktopWindow();
                let shell = GetShellWindow();
                let is_shell_window = hwnd == desktop || hwnd == shell;

                let mut pid: u32 = 0;
                let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if pid == 0 {
                    return None;
                }

                let mut title = String::new();
                let title_len = GetWindowTextLengthW(hwnd);
                if title_len > 0 {
                    let mut buf = vec![0u16; (title_len + 1) as usize];
                    let copied = GetWindowTextW(hwnd, &mut buf);
                    if copied > 0 {
                        title = String::from_utf16_lossy(&buf[..copied as usize]);
                    }
                }

                let mut exe_name = String::new();
                if let Ok(proc_handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                    let mut path_buf = vec![0u16; 1024];
                    let mut size = path_buf.len() as u32;
                    if QueryFullProcessImageNameW(
                        proc_handle,
                        PROCESS_NAME_FORMAT(0),
                        PWSTR(path_buf.as_mut_ptr()),
                        &mut size,
                    )
                    .is_ok()
                        && size > 0
                    {
                        let full = String::from_utf16_lossy(&path_buf[..size as usize]);
                        if let Some(file) = full.rsplit(['\\', '/']).next() {
                            exe_name = file.to_ascii_lowercase();
                        }
                    }
                    let _ = CloseHandle(proc_handle);
                }

                let identifier = if !exe_name.is_empty() {
                    exe_name.clone()
                } else if !title.is_empty() {
                    title.to_ascii_lowercase()
                } else {
                    format!("pid:{pid}")
                };

                let name = if !exe_name.is_empty() {
                    let stem = exe_name.strip_suffix(".exe").unwrap_or(&exe_name);
                    let mut chars = stem.chars();
                    match chars.next() {
                        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                        None => title.clone(),
                    }
                } else if !title.is_empty() {
                    title
                } else {
                    identifier.clone()
                };

                let mut is_fullscreen = false;
                if !is_shell_window {
                    let mut rc_win = RECT::default();
                    if GetWindowRect(hwnd, &mut rc_win).is_ok() {
                        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                        let mut mi = MONITORINFO {
                            cbSize: size_of::<MONITORINFO>() as u32,
                            ..Default::default()
                        };
                        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                            let rc_mon = mi.rcMonitor;
                            let w = rc_win.right - rc_win.left;
                            let h = rc_win.bottom - rc_win.top;
                            if w >= 200 && h >= 200 {
                                is_fullscreen = (rc_win.left - rc_mon.left).abs() <= 4
                                    && (rc_win.top - rc_mon.top).abs() <= 4
                                    && (rc_win.right - rc_mon.right).abs() <= 4
                                    && (rc_win.bottom - rc_mon.bottom).abs() <= 4;
                            }
                        }
                    }
                }

                Some(ForegroundAppInfo {
                    name,
                    identifier,
                    pid,
                    is_fullscreen,
                })
            }
        }

        fn warp_cursor(
            &self,
            target_x_norm: f32,
            target_y_norm: f32,
            edge_inset_px: f32,
            save_undo_snapshot: bool,
        ) {
            unsafe {
                let mut cur = POINT::default();
                let have_cur = GetCursorPos(&mut cur).is_ok();
                if save_undo_snapshot && have_cur {
                    if let Ok(mut slot) = self.last_pre_warp_pos.lock() {
                        *slot = Some((cur.x, cur.y));
                    }
                }

                let hmon = MonitorFromPoint(cur, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if !GetMonitorInfoW(hmon, &mut mi).as_bool() {
                    return;
                }
                let rc = mi.rcMonitor;
                let w = (rc.right - rc.left) as f32;
                let h = (rc.bottom - rc.top) as f32;
                let inset = edge_inset_px.clamp(0.0, (w.min(h) * 0.45).max(0.0));
                let usable_w = (w - inset * 2.0).max(1.0);
                let usable_h = (h - inset * 2.0).max(1.0);
                let x = (rc.left as f32 + inset + target_x_norm.clamp(0.0, 1.0) * usable_w).round() as i32;
                let y = (rc.top as f32 + inset + target_y_norm.clamp(0.0, 1.0) * usable_h).round() as i32;
                let _ = SetCursorPos(x, y);
            }
        }

        fn undo_last_warp(&self) {
            let saved = self
                .last_pre_warp_pos
                .lock()
                .ok()
                .and_then(|mut slot| slot.take());
            if let Some((x, y)) = saved {
                unsafe {
                    let _ = SetCursorPos(x, y);
                }
            }
        }

        fn is_any_mouse_button_down(&self) -> bool {
            unsafe {
                GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0
                    || GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0
            }
        }

        fn check_accessibility_permission(&self) -> bool {
            true
        }

        fn request_accessibility_permission(&self) {}

        fn permission_status(&self) -> PermissionStatus {
            PermissionStatus {
                accessibility_granted: true,
                platform: "windows".into(),
            }
        }

        fn shutdown(&self) {
            self.set_cursor_frozen(false);
            let raw = self.shutdown_hwnd.load(Ordering::Acquire);
            if raw != 0 {
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(raw as *mut c_void)),
                        WM_CLOSE,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
            if let Ok(mut slot) = self.hook_thread.lock() {
                if let Some(handle) = slot.take() {
                    let _ = handle.join();
                }
            }
        }
    }

    impl Drop for WindowsOsController {
        fn drop(&mut self) {
            self.shutdown();
        }
    }
}

#[cfg(target_os = "windows")]
pub use win32::WindowsOsController;

#[cfg(not(target_os = "windows"))]
mod stub {
    use std::sync::atomic::{AtomicBool, Ordering};

    use glide_engine::{
        AppEntry, ForegroundAppInfo, OsController, PermissionStatus, RailKind,
    };

    #[derive(Default)]
    pub struct WindowsOsController {
        frozen: AtomicBool,
    }

    impl WindowsOsController {
        pub fn new() -> Self {
            Self::default()
        }
    }

    impl OsController for WindowsOsController {
        fn set_cursor_frozen(&self, frozen: bool) {
            self.frozen.store(frozen, Ordering::Release);
        }
        fn is_cursor_frozen(&self) -> bool {
            self.frozen.load(Ordering::Acquire)
        }
        fn get_brightness(&self) -> Option<f32> {
            None
        }
        fn adjust_brightness_delta(&self, _delta: f32) -> Option<f32> {
            None
        }
        fn get_volume(&self) -> Option<f32> {
            None
        }
        fn adjust_volume_delta(&self, _delta: f32) -> Option<f32> {
            None
        }
        fn timeline_seek_step(&self, _direction: i8) {}
        fn haptic_detent(&self, _rail: RailKind) {}
        fn haptic_anchor_pulse(&self) {}
        fn haptic_confirm_pulse(&self) {}
        fn list_running_apps(&self) -> Vec<AppEntry> {
            Vec::new()
        }
        fn prewarm_app_icons(&self) {}
        fn activate_app(&self, _pid: u32) -> Result<(), String> {
            Ok(())
        }
        fn foreground_app(&self) -> Option<ForegroundAppInfo> {
            None
        }
        fn warp_cursor(&self, _x: f32, _y: f32, _inset: f32, _save: bool) {}
        fn undo_last_warp(&self) {}
        fn is_any_mouse_button_down(&self) -> bool {
            false
        }
        fn check_accessibility_permission(&self) -> bool {
            true
        }
        fn request_accessibility_permission(&self) {}
        fn permission_status(&self) -> PermissionStatus {
            PermissionStatus {
                accessibility_granted: true,
                platform: "windows-stub".into(),
            }
        }
        fn shutdown(&self) {}
    }
}

#[cfg(not(target_os = "windows"))]
pub use stub::WindowsOsController;
