//! macOS OS action controller: Accessibility trust check, `CGEventTap` cursor freeze,
//! CoreAudio volume, `DisplayServices` brightness (runtime `dlopen`), `CGEventPost`
//! timeline seek arrows, and native Taptic Engine haptics.

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{c_char, c_void};
    use std::mem::{size_of, transmute_copy};
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    use glide_engine::{AppEntry, ForegroundAppInfo, OsController, PermissionStatus, RailKind};

    use crate::apps::macos::MacAppManager;

    type CFTypeRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CFAllocatorRef = *const c_void;
    type CFRunLoopRef = *mut c_void;
    type CFRunLoopSourceRef = *mut c_void;
    type CFMachPortRef = *mut c_void;
    type CGEventTapProxy = *mut c_void;
    type CGEventRef = *mut c_void;
    type CGEventSourceRef = *const c_void;
    type CGDirectDisplayID = u32;
    type AudioObjectID = u32;
    type OSStatus = i32;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct AudioObjectPropertyAddress {
        m_selector: u32,
        m_scope: u32,
        m_element: u32,
    }

    type CGEventTapCallBack = extern "C" fn(
        proxy: CGEventTapProxy,
        event_type: u32,
        event: CGEventRef,
        user_info: *mut c_void,
    ) -> CGEventRef;

    const K_AUDIO_OBJECT_SYSTEM_OBJECT: AudioObjectID = 1;
    const K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL: u32 = u32::from_be_bytes(*b"glob");
    const K_AUDIO_OBJECT_PROPERTY_SCOPE_OUTPUT: u32 = u32::from_be_bytes(*b"outp");
    const K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN: u32 = 0;
    const K_AUDIO_HARDWARE_PROPERTY_DEFAULT_OUTPUT_DEVICE: u32 = u32::from_be_bytes(*b"dOut");
    const K_AUDIO_HARDWARE_SERVICE_VIRTUAL_MAIN_VOLUME: u32 = u32::from_be_bytes(*b"vmvc");
    const K_AUDIO_DEVICE_PROPERTY_VOLUME_SCALAR: u32 = u32::from_be_bytes(*b"volm");

    const K_CG_HID_EVENT_TAP: u32 = 0;
    const K_CG_SESSION_EVENT_TAP: u32 = 1;
    const K_CG_HEAD_INSERT_EVENT_TAP: u32 = 0;
    const K_CG_EVENT_TAP_OPTION_DEFAULT: u32 = 0;
    const K_CG_EVENT_MOUSE_MOVED: u32 = 5;
    const K_CG_EVENT_LEFT_MOUSE_DRAGGED: u32 = 6;
    const K_CG_EVENT_RIGHT_MOUSE_DRAGGED: u32 = 7;
    const K_CG_EVENT_TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
    const K_CG_EVENT_TAP_DISABLED_BY_USER_INPUT: u32 = 0xFFFF_FFFF;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct CGSize {
        width: f64,
        height: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    const KEYCODE_LEFT_ARROW: u16 = 123;
    const KEYCODE_RIGHT_ARROW: u16 = 124;

    const K_CG_EVENT_SOURCE_STATE_COMBINED: i32 = 0;
    const K_CG_MOUSE_BUTTON_LEFT: u32 = 0;
    const K_CG_MOUSE_BUTTON_RIGHT: u32 = 1;

    const NSHAPTIC_PATTERN_GENERIC: isize = 0;
    const NSHAPTIC_PATTERN_ALIGNMENT: isize = 1;
    const NSHAPTIC_PATTERN_LEVEL_CHANGE: isize = 2;
    const NSHAPTIC_PERFORMANCE_TIME_NOW: usize = 1;

    const DISPLAY_SERVICES_PATH: &[u8] =
        b"/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices\0";
    const CACHE_STALE_AFTER: Duration = Duration::from_millis(400);

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFBooleanTrue: CFTypeRef;
        static kCFRunLoopCommonModes: CFStringRef;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;

        fn CFDictionaryCreate(
            allocator: CFAllocatorRef,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> CFDictionaryRef;
        fn CFRelease(cf: CFTypeRef);
        fn CFMachPortCreateRunLoopSource(
            allocator: CFAllocatorRef,
            port: CFMachPortRef,
            order: isize,
        ) -> CFRunLoopSourceRef;
        fn CFRunLoopGetCurrent() -> CFRunLoopRef;
        fn CFRunLoopAddSource(rl: CFRunLoopRef, source: CFRunLoopSourceRef, mode: CFStringRef);
        fn CFRunLoopRun();
        fn CFRunLoopStop(rl: CFRunLoopRef);
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        static kAXTrustedCheckOptionPrompt: CFStringRef;
        fn AXIsProcessTrusted() -> bool;
        fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGMainDisplayID() -> CGDirectDisplayID;
        fn CGGetDisplaysWithPoint(
            point: CGPoint,
            max_displays: u32,
            displays: *mut CGDirectDisplayID,
            matching_display_count: *mut u32,
        ) -> i32;
        fn CGDisplayBounds(display: CGDirectDisplayID) -> CGRect;
        fn CGWarpMouseCursorPosition(new_cursor_position: CGPoint) -> i32;
        fn CGAssociateMouseAndMouseCursorPosition(connected: i32) -> i32;
        fn CGEventCreate(source: CGEventSourceRef) -> CGEventRef;
        fn CGEventGetLocation(event: CGEventRef) -> CGPoint;
        fn CGEventSourceButtonState(state_id: i32, button: u32) -> bool;
        fn CGEventTapCreate(
            tap: u32,
            place: u32,
            options: u32,
            events_of_interest: u64,
            callback: CGEventTapCallBack,
            user_info: *mut c_void,
        ) -> CFMachPortRef;
        fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
        fn CGEventCreateKeyboardEvent(
            source: CGEventSourceRef,
            virtual_key: u16,
            key_down: bool,
        ) -> CGEventRef;
        fn CGEventPost(tap: u32, event: CGEventRef);
    }

    #[link(name = "CoreAudio", kind = "framework")]
    extern "C" {
        fn AudioObjectHasProperty(
            in_object_id: AudioObjectID,
            in_address: *const AudioObjectPropertyAddress,
        ) -> bool;
        fn AudioObjectGetPropertyData(
            in_object_id: AudioObjectID,
            in_address: *const AudioObjectPropertyAddress,
            in_qualifier_data_size: u32,
            in_qualifier_data: *const c_void,
            io_data_size: *mut u32,
            out_data: *mut c_void,
        ) -> OSStatus;
        fn AudioObjectSetPropertyData(
            in_object_id: AudioObjectID,
            in_address: *const AudioObjectPropertyAddress,
            in_qualifier_data_size: u32,
            in_qualifier_data: *const c_void,
            in_data_size: u32,
            in_data: *const c_void,
        ) -> OSStatus;
    }

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    extern "C" {
        static _dispatch_main_q: c_void;
        fn dispatch_async_f(
            queue: *const c_void,
            context: *mut c_void,
            work: extern "C" fn(*mut c_void),
        );
    }

    type FnGetBrightness = unsafe extern "C" fn(CGDirectDisplayID, *mut f32) -> i32;
    type FnSetBrightness = unsafe extern "C" fn(CGDirectDisplayID, f32) -> i32;

    struct DisplayServicesApi {
        _handle: *mut c_void,
        get_brightness: FnGetBrightness,
        set_brightness: FnSetBrightness,
    }

    unsafe impl Send for DisplayServicesApi {}
    unsafe impl Sync for DisplayServicesApi {}

    impl DisplayServicesApi {
        fn load() -> Option<Self> {
            unsafe {
                let handle = libc::dlopen(
                    DISPLAY_SERVICES_PATH.as_ptr() as *const c_char,
                    libc::RTLD_NOW | libc::RTLD_LOCAL,
                );
                if handle.is_null() {
                    return None;
                }
                let get_ptr = libc::dlsym(handle, b"DisplayServicesGetBrightness\0".as_ptr() as _);
                let set_ptr = libc::dlsym(handle, b"DisplayServicesSetBrightness\0".as_ptr() as _);
                if get_ptr.is_null() || set_ptr.is_null() {
                    return None;
                }
                debug_assert_eq!(size_of::<FnGetBrightness>(), size_of::<*mut c_void>());
                debug_assert_eq!(size_of::<FnSetBrightness>(), size_of::<*mut c_void>());
                Some(Self {
                    _handle: handle,
                    get_brightness: transmute_copy(&get_ptr),
                    set_brightness: transmute_copy(&set_ptr),
                })
            }
        }
    }

    struct TapContext {
        cursor_frozen: Arc<AtomicBool>,
        tap_port: AtomicUsize,
    }

    extern "C" fn mouse_event_tap_callback(
        _proxy: CGEventTapProxy,
        event_type: u32,
        event: CGEventRef,
        user_info: *mut c_void,
    ) -> CGEventRef {
        if user_info.is_null() {
            return event;
        }
        let ctx = unsafe { &*(user_info as *const TapContext) };

        if event_type == K_CG_EVENT_TAP_DISABLED_BY_TIMEOUT
            || event_type == K_CG_EVENT_TAP_DISABLED_BY_USER_INPUT
        {
            let port = ctx.tap_port.load(Ordering::Acquire) as CFMachPortRef;
            if !port.is_null() {
                unsafe { CGEventTapEnable(port, true) };
            }
            return event;
        }

        if ctx.cursor_frozen.load(Ordering::Acquire) {
            // Swallow pointer motion cleanly while an edge rail is armed/active.
            return null_mut();
        }
        event
    }

    extern "C" fn fire_haptic_alignment_on_main(_ctx: *mut c_void) {
        fire_haptic_pattern(NSHAPTIC_PATTERN_ALIGNMENT);
    }

    extern "C" fn fire_haptic_generic_on_main(_ctx: *mut c_void) {
        fire_haptic_pattern(NSHAPTIC_PATTERN_GENERIC);
    }

    extern "C" fn fire_haptic_level_change_on_main(_ctx: *mut c_void) {
        fire_haptic_pattern(NSHAPTIC_PATTERN_LEVEL_CHANGE);
    }

    fn fire_haptic_pattern(pattern: isize) {
        unsafe {
            let cls = objc_getClass(b"NSHapticFeedbackManager\0".as_ptr() as *const c_char);
            if cls.is_null() {
                return;
            }
            let sel_default = sel_registerName(b"defaultPerformer\0".as_ptr() as *const c_char);
            let sel_perform = sel_registerName(
                b"performFeedbackPattern:performanceTime:\0".as_ptr() as *const c_char,
            );

            let send_0: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const c_void);
            let performer = send_0(cls, sel_default);
            if performer.is_null() {
                return;
            }

            let send_2: extern "C" fn(*mut c_void, *mut c_void, isize, usize) =
                std::mem::transmute(objc_msgSend as *const c_void);
            send_2(performer, sel_perform, pattern, NSHAPTIC_PERFORMANCE_TIME_NOW);
        }
    }

    #[derive(Default)]
    struct ScalarCache {
        value: Option<f32>,
        updated_at: Option<Instant>,
    }

    /// Live macOS OS controller for cursor freeze, zero-suppression anchor warp,
    /// volume, brightness, timeline scrub, running app glider, and haptics.
    pub struct MacOsController {
        cursor_frozen: Arc<AtomicBool>,
        tap_run_loop: Arc<AtomicUsize>,
        tap_thread: Mutex<Option<JoinHandle<()>>>,
        display_api: Option<DisplayServicesApi>,
        brightness_cache: Mutex<ScalarCache>,
        volume_cache: Mutex<ScalarCache>,
        last_pre_warp_pos: Mutex<Option<(f64, f64)>>,
        app_manager: MacAppManager,
    }

    impl Default for MacOsController {
        fn default() -> Self {
            Self::new()
        }
    }

    impl MacOsController {
        pub fn new() -> Self {
            let ctrl = Self {
                cursor_frozen: Arc::new(AtomicBool::new(false)),
                tap_run_loop: Arc::new(AtomicUsize::new(0)),
                tap_thread: Mutex::new(None),
                display_api: DisplayServicesApi::load(),
                brightness_cache: Mutex::new(ScalarCache::default()),
                volume_cache: Mutex::new(ScalarCache::default()),
                last_pre_warp_pos: Mutex::new(None),
                app_manager: MacAppManager::new(),
            };
            ctrl.ensure_event_tap_started();
            ctrl
        }

        fn current_cursor_pos() -> Option<CGPoint> {
            unsafe {
                let ev = CGEventCreate(null());
                if ev.is_null() {
                    return None;
                }
                let pt = CGEventGetLocation(ev);
                CFRelease(ev);
                if pt.x.is_finite() && pt.y.is_finite() {
                    Some(pt)
                } else {
                    None
                }
            }
        }

        fn active_display_bounds(cursor: Option<CGPoint>) -> CGRect {
            unsafe {
                let mut display_id = CGMainDisplayID();
                if let Some(pt) = cursor {
                    let mut hit: CGDirectDisplayID = 0;
                    let mut count: u32 = 0;
                    if CGGetDisplaysWithPoint(pt, 1, &mut hit, &mut count) == 0 && count > 0 {
                        display_id = hit;
                    }
                }
                CGDisplayBounds(display_id)
            }
        }

        /// Starts the `glide-event-tap` OS thread once Accessibility trust is available.
        /// Safe to call repeatedly; if Accessibility is missing it returns silently without crashing.
        pub fn ensure_event_tap_started(&self) {
            if !self.check_accessibility_permission() {
                return;
            }
            let Ok(mut slot) = self.tap_thread.lock() else {
                return;
            };
            if slot.is_some() {
                return;
            }

            let frozen = Arc::clone(&self.cursor_frozen);
            let rl_slot = Arc::clone(&self.tap_run_loop);

            let spawned = thread::Builder::new()
                .name("glide-event-tap".into())
                .spawn(move || unsafe {
                    let mask = (1u64 << K_CG_EVENT_MOUSE_MOVED)
                        | (1u64 << K_CG_EVENT_LEFT_MOUSE_DRAGGED)
                        | (1u64 << K_CG_EVENT_RIGHT_MOUSE_DRAGGED);

                    let ctx = Box::new(TapContext {
                        cursor_frozen: frozen,
                        tap_port: AtomicUsize::new(0),
                    });
                    let ctx_ptr = Box::into_raw(ctx);

                    let tap = CGEventTapCreate(
                        K_CG_SESSION_EVENT_TAP,
                        K_CG_HEAD_INSERT_EVENT_TAP,
                        K_CG_EVENT_TAP_OPTION_DEFAULT,
                        mask,
                        mouse_event_tap_callback,
                        ctx_ptr as *mut c_void,
                    );

                    if tap.is_null() {
                        drop(Box::from_raw(ctx_ptr));
                        return;
                    }

                    (*ctx_ptr).tap_port.store(tap as usize, Ordering::Release);

                    let source = CFMachPortCreateRunLoopSource(null(), tap, 0);
                    if source.is_null() {
                        CFRelease(tap);
                        drop(Box::from_raw(ctx_ptr));
                        return;
                    }

                    let rl = CFRunLoopGetCurrent();
                    rl_slot.store(rl as usize, Ordering::Release);
                    CFRunLoopAddSource(rl, source, kCFRunLoopCommonModes);
                    CGEventTapEnable(tap, true);

                    CFRunLoopRun();

                    rl_slot.store(0, Ordering::Release);
                    (*ctx_ptr).tap_port.store(0, Ordering::Release);
                    CFRelease(source);
                    CFRelease(tap);
                    drop(Box::from_raw(ctx_ptr));
                });

            if let Ok(handle) = spawned {
                *slot = Some(handle);
            }
        }

        fn default_output_device() -> Option<AudioObjectID> {
            let addr = AudioObjectPropertyAddress {
                m_selector: K_AUDIO_HARDWARE_PROPERTY_DEFAULT_OUTPUT_DEVICE,
                m_scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
                m_element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
            };
            let mut dev: AudioObjectID = 0;
            let mut size = size_of::<AudioObjectID>() as u32;
            let status = unsafe {
                AudioObjectGetPropertyData(
                    K_AUDIO_OBJECT_SYSTEM_OBJECT,
                    &addr,
                    0,
                    null(),
                    &mut size,
                    (&mut dev as *mut AudioObjectID) as *mut c_void,
                )
            };
            if status == 0 && dev != 0 {
                Some(dev)
            } else {
                None
            }
        }

        fn read_raw_volume() -> Option<f32> {
            let dev = Self::default_output_device()?;
            let virtual_addr = AudioObjectPropertyAddress {
                m_selector: K_AUDIO_HARDWARE_SERVICE_VIRTUAL_MAIN_VOLUME,
                m_scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_OUTPUT,
                m_element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
            };
            unsafe {
                if AudioObjectHasProperty(dev, &virtual_addr) {
                    let mut vol: f32 = 0.0;
                    let mut size = size_of::<f32>() as u32;
                    if AudioObjectGetPropertyData(
                        dev,
                        &virtual_addr,
                        0,
                        null(),
                        &mut size,
                        (&mut vol as *mut f32) as *mut c_void,
                    ) == 0
                    {
                        return Some(vol.clamp(0.0, 1.0));
                    }
                }

                // Fallback: channel 1/2 scalar volume.
                let mut sum = 0.0_f32;
                let mut count = 0u32;
                for ch in [1u32, 2u32, 0u32] {
                    let addr = AudioObjectPropertyAddress {
                        m_selector: K_AUDIO_DEVICE_PROPERTY_VOLUME_SCALAR,
                        m_scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_OUTPUT,
                        m_element: ch,
                    };
                    if !AudioObjectHasProperty(dev, &addr) {
                        continue;
                    }
                    let mut vol: f32 = 0.0;
                    let mut size = size_of::<f32>() as u32;
                    if AudioObjectGetPropertyData(
                        dev,
                        &addr,
                        0,
                        null(),
                        &mut size,
                        (&mut vol as *mut f32) as *mut c_void,
                    ) == 0
                    {
                        sum += vol.clamp(0.0, 1.0);
                        count += 1;
                        if ch == 0 {
                            break;
                        }
                    }
                }
                if count > 0 {
                    Some((sum / count as f32).clamp(0.0, 1.0))
                } else {
                    None
                }
            }
        }

        fn write_raw_volume(value: f32) -> bool {
            let Some(dev) = Self::default_output_device() else {
                return false;
            };
            let clamped = value.clamp(0.0, 1.0);
            let virtual_addr = AudioObjectPropertyAddress {
                m_selector: K_AUDIO_HARDWARE_SERVICE_VIRTUAL_MAIN_VOLUME,
                m_scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_OUTPUT,
                m_element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
            };
            unsafe {
                if AudioObjectHasProperty(dev, &virtual_addr) {
                    let status = AudioObjectSetPropertyData(
                        dev,
                        &virtual_addr,
                        0,
                        null(),
                        size_of::<f32>() as u32,
                        (&clamped as *const f32) as *const c_void,
                    );
                    if status == 0 {
                        return true;
                    }
                }

                let mut ok = false;
                for ch in [1u32, 2u32, 0u32] {
                    let addr = AudioObjectPropertyAddress {
                        m_selector: K_AUDIO_DEVICE_PROPERTY_VOLUME_SCALAR,
                        m_scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_OUTPUT,
                        m_element: ch,
                    };
                    if !AudioObjectHasProperty(dev, &addr) {
                        continue;
                    }
                    let status = AudioObjectSetPropertyData(
                        dev,
                        &addr,
                        0,
                        null(),
                        size_of::<f32>() as u32,
                        (&clamped as *const f32) as *const c_void,
                    );
                    if status == 0 {
                        ok = true;
                        if ch == 0 {
                            break;
                        }
                    }
                }
                ok
            }
        }

        fn read_raw_brightness(&self) -> Option<f32> {
            let api = self.display_api.as_ref()?;
            let mut val: f32 = 0.0;
            let rc = unsafe { (api.get_brightness)(CGMainDisplayID(), &mut val) };
            if rc == 0 && val.is_finite() {
                Some(val.clamp(0.0, 1.0))
            } else {
                None
            }
        }

        fn write_raw_brightness(&self, value: f32) -> bool {
            let Some(api) = self.display_api.as_ref() else {
                return false;
            };
            let rc = unsafe { (api.set_brightness)(CGMainDisplayID(), value.clamp(0.0, 1.0)) };
            rc == 0
        }
    }

    impl OsController for MacOsController {
        fn set_cursor_frozen(&self, frozen: bool) {
            self.cursor_frozen.store(frozen, Ordering::Release);
            if frozen {
                self.ensure_event_tap_started();
            }
        }

        fn is_cursor_frozen(&self) -> bool {
            self.cursor_frozen.load(Ordering::Acquire)
        }

        fn get_brightness(&self) -> Option<f32> {
            let val = self.read_raw_brightness()?;
            if let Ok(mut cache) = self.brightness_cache.lock() {
                cache.value = Some(val);
                cache.updated_at = Some(Instant::now());
            }
            Some(val)
        }

        fn adjust_brightness_delta(&self, delta: f32) -> Option<f32> {
            let now = Instant::now();
            let base = {
                let mut cache = self.brightness_cache.lock().ok()?;
                let stale = cache
                    .updated_at
                    .map(|t| now.saturating_duration_since(t) > CACHE_STALE_AFTER)
                    .unwrap_or(true);
                if stale {
                    cache.value = self.read_raw_brightness().or(cache.value);
                }
                let next = (cache.value.unwrap_or(0.5) + delta).clamp(0.0, 1.0);
                cache.value = Some(next);
                cache.updated_at = Some(now);
                next
            };
            let _ = self.write_raw_brightness(base);
            Some(base)
        }

        fn get_volume(&self) -> Option<f32> {
            let val = Self::read_raw_volume()?;
            if let Ok(mut cache) = self.volume_cache.lock() {
                cache.value = Some(val);
                cache.updated_at = Some(Instant::now());
            }
            Some(val)
        }

        fn adjust_volume_delta(&self, delta: f32) -> Option<f32> {
            let now = Instant::now();
            let next = {
                let mut cache = self.volume_cache.lock().ok()?;
                let stale = cache
                    .updated_at
                    .map(|t| now.saturating_duration_since(t) > CACHE_STALE_AFTER)
                    .unwrap_or(true);
                if stale {
                    cache.value = Self::read_raw_volume().or(cache.value);
                }
                let val = (cache.value.unwrap_or(0.5) + delta).clamp(0.0, 1.0);
                cache.value = Some(val);
                cache.updated_at = Some(now);
                val
            };
            let _ = Self::write_raw_volume(next);
            Some(next)
        }

        fn timeline_seek_step(&self, direction: i8) {
            if direction == 0 {
                return;
            }
            let keycode = if direction > 0 {
                KEYCODE_RIGHT_ARROW
            } else {
                KEYCODE_LEFT_ARROW
            };
            unsafe {
                let down = CGEventCreateKeyboardEvent(null(), keycode, true);
                if !down.is_null() {
                    CGEventPost(K_CG_HID_EVENT_TAP, down);
                    CFRelease(down);
                }
                let up = CGEventCreateKeyboardEvent(null(), keycode, false);
                if !up.is_null() {
                    CGEventPost(K_CG_HID_EVENT_TAP, up);
                    CFRelease(up);
                }
            }
        }

        fn haptic_detent(&self, _rail: RailKind) {
            unsafe {
                dispatch_async_f(&_dispatch_main_q, null_mut(), fire_haptic_alignment_on_main);
            }
        }

        fn haptic_anchor_pulse(&self) {
            unsafe {
                dispatch_async_f(&_dispatch_main_q, null_mut(), fire_haptic_generic_on_main);
            }
        }

        fn haptic_confirm_pulse(&self) {
            unsafe {
                dispatch_async_f(&_dispatch_main_q, null_mut(), fire_haptic_level_change_on_main);
            }
        }

        fn list_running_apps(&self) -> Vec<AppEntry> {
            self.app_manager.list_running_apps()
        }

        fn prewarm_app_icons(&self) {
            self.app_manager.prewarm_icons();
        }

        fn activate_app(&self, pid: u32) -> Result<(), String> {
            self.app_manager.activate_app(pid)
        }

        fn foreground_app(&self) -> Option<ForegroundAppInfo> {
            self.app_manager.foreground_app()
        }

        fn warp_cursor(
            &self,
            target_x_norm: f32,
            target_y_norm: f32,
            edge_inset_px: f32,
            save_undo_snapshot: bool,
        ) {
            let current = Self::current_cursor_pos();
            if save_undo_snapshot {
                if let (Some(pt), Ok(mut slot)) = (current, self.last_pre_warp_pos.lock()) {
                    *slot = Some((pt.x, pt.y));
                }
            }

            let bounds = Self::active_display_bounds(current);
            if bounds.size.width <= 1.0 || bounds.size.height <= 1.0 {
                return;
            }
            let max_inset = (bounds.size.width.min(bounds.size.height) * 0.45).max(0.0);
            let inset = (edge_inset_px as f64).clamp(0.0, max_inset);
            let usable_w = (bounds.size.width - inset * 2.0).max(1.0);
            let usable_h = (bounds.size.height - inset * 2.0).max(1.0);

            let x = bounds.origin.x + inset + (target_x_norm.clamp(0.0, 1.0) as f64) * usable_w;
            let y = bounds.origin.y + inset + (target_y_norm.clamp(0.0, 1.0) as f64) * usable_h;

            unsafe {
                let _ = CGWarpMouseCursorPosition(CGPoint { x, y });
                // Immediately cancel macOS's default 250ms post-warp local event suppression.
                let _ = CGAssociateMouseAndMouseCursorPosition(1);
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
                    let _ = CGWarpMouseCursorPosition(CGPoint { x, y });
                    let _ = CGAssociateMouseAndMouseCursorPosition(1);
                }
            }
        }

        fn is_any_mouse_button_down(&self) -> bool {
            unsafe {
                CGEventSourceButtonState(K_CG_EVENT_SOURCE_STATE_COMBINED, K_CG_MOUSE_BUTTON_LEFT)
                    || CGEventSourceButtonState(
                        K_CG_EVENT_SOURCE_STATE_COMBINED,
                        K_CG_MOUSE_BUTTON_RIGHT,
                    )
            }
        }

        fn check_accessibility_permission(&self) -> bool {
            unsafe { AXIsProcessTrusted() }
        }

        fn request_accessibility_permission(&self) {
            unsafe {
                let keys = [kAXTrustedCheckOptionPrompt as *const c_void];
                let values = [kCFBooleanTrue];
                let opts = CFDictionaryCreate(
                    null(),
                    keys.as_ptr(),
                    values.as_ptr(),
                    1,
                    &kCFTypeDictionaryKeyCallBacks,
                    &kCFTypeDictionaryValueCallBacks,
                );
                if !opts.is_null() {
                    let _ = AXIsProcessTrustedWithOptions(opts);
                    CFRelease(opts);
                }
            }
            self.ensure_event_tap_started();
        }

        fn permission_status(&self) -> PermissionStatus {
            let granted = self.check_accessibility_permission();
            if granted {
                self.ensure_event_tap_started();
            }
            PermissionStatus {
                accessibility_granted: granted,
                platform: "macos".into(),
            }
        }

        fn shutdown(&self) {
            self.cursor_frozen.store(false, Ordering::Release);
            let rl = self.tap_run_loop.load(Ordering::Acquire) as CFRunLoopRef;
            if !rl.is_null() {
                unsafe { CFRunLoopStop(rl) };
            }
            if let Ok(mut slot) = self.tap_thread.lock() {
                if let Some(handle) = slot.take() {
                    let _ = handle.join();
                }
            }
        }
    }

    impl Drop for MacOsController {
        fn drop(&mut self) {
            self.shutdown();
        }
    }
}

#[cfg(target_os = "macos")]
pub use macos::MacOsController;

#[cfg(not(target_os = "macos"))]
mod stub {
    use std::sync::atomic::{AtomicBool, Ordering};

    use glide_engine::{AppEntry, ForegroundAppInfo, OsController, PermissionStatus, RailKind};

    #[derive(Default)]
    pub struct MacOsController {
        frozen: AtomicBool,
    }

    impl MacOsController {
        pub fn new() -> Self {
            Self::default()
        }
    }

    impl OsController for MacOsController {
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
                platform: "macos-stub".into(),
            }
        }
        fn shutdown(&self) {}
    }
}

#[cfg(not(target_os = "macos"))]
pub use stub::MacOsController;
