//! Pure-Rust base64 encoder + macOS `NSWorkspace` / `NSRunningApplication` enumeration,
//! thread-safe `64×64` PNG icon caching, and instant app activation.

const BASE64_CHARS: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Zero-dependency RFC 4648 base64 encoder for cached 64×64 PNG app icons.
pub fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0;
    while i < input.len() {
        let b0 = input[i] as u32;
        let b1 = if i + 1 < input.len() { input[i + 1] as u32 } else { 0 };
        let b2 = if i + 2 < input.len() { input[i + 2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(BASE64_CHARS[((triple >> 18) & 0x3F) as usize] as char);
        out.push(BASE64_CHARS[((triple >> 12) & 0x3F) as usize] as char);
        if i + 1 < input.len() {
            out.push(BASE64_CHARS[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < input.len() {
            out.push(BASE64_CHARS[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

#[cfg(target_os = "macos")]
pub mod macos {
    use std::collections::HashMap;
    use std::ffi::{c_char, c_void, CStr};
    use std::ptr::null_mut;
    use std::sync::Mutex;

    use glide_engine::{AppEntry, ForegroundAppInfo};

    use super::base64_encode;

    type Id = *mut c_void;
    type Sel = *mut c_void;
    type CFTypeRef = *const c_void;
    type CFArrayRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CFNumberRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFIndex = isize;
    type CGImageRef = *mut c_void;
    type CGContextRef = *mut c_void;
    type CGColorSpaceRef = *mut c_void;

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

    const NS_ACTIVATION_POLICY_REGULAR: isize = 0;
    const NS_ACTIVATE_ALL_WINDOWS_AND_IGNORE_OTHERS: usize = 3;
    const NS_BITMAP_IMAGE_FILE_TYPE_PNG: usize = 4;
    const K_CG_IMAGE_ALPHA_PREMULTIPLIED_LAST: u32 = 1;
    const K_CG_BITMAP_BYTE_ORDER_32_BIG: u32 = 4 << 12;
    const ICON_PX: usize = 64;
    const K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY: u32 = 1 << 0;
    const K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS: u32 = 1 << 4;
    const K_CF_NUMBER_SINT32_TYPE: isize = 3;
    const K_CF_NUMBER_SINT64_TYPE: isize = 4;

    #[link(name = "AppKit", kind = "framework")]
    extern "C" {}

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFArrayGetCount(the_array: CFArrayRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: CFIndex) -> *const c_void;
        fn CFDictionaryGetValue(the_dict: CFDictionaryRef, key: *const c_void) -> *const c_void;
        fn CFNumberGetValue(number: CFNumberRef, the_type: isize, value_ptr: *mut c_void) -> bool;
        fn CFRelease(cf: CFTypeRef);
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        static kCGWindowOwnerPID: CFStringRef;
        static kCGWindowLayer: CFStringRef;
        static kCGWindowBounds: CFStringRef;

        fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> CFArrayRef;
        fn CGRectMakeWithDictionaryRepresentation(
            dict: CFDictionaryRef,
            rect: *mut CGRect,
        ) -> bool;
        fn CGMainDisplayID() -> u32;
        fn CGGetDisplaysWithRect(
            rect: CGRect,
            max_displays: u32,
            displays: *mut u32,
            matching_display_count: *mut u32,
        ) -> i32;
        fn CGDisplayBounds(display: u32) -> CGRect;

        fn CGColorSpaceCreateDeviceRGB() -> CGColorSpaceRef;
        fn CGColorSpaceRelease(space: CGColorSpaceRef);
        fn CGBitmapContextCreate(
            data: *mut c_void,
            width: usize,
            height: usize,
            bits_per_component: usize,
            bytes_per_row: usize,
            space: CGColorSpaceRef,
            bitmap_info: u32,
        ) -> CGContextRef;
        fn CGContextClearRect(c: CGContextRef, rect: CGRect);
        fn CGContextDrawImage(c: CGContextRef, rect: CGRect, image: CGImageRef);
        fn CGBitmapContextCreateImage(c: CGContextRef) -> CGImageRef;
        fn CGContextRelease(c: CGContextRef);
        fn CGImageRelease(image: CGImageRef);
    }

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend();
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(pool: *mut c_void);
    }

    #[inline]
    unsafe fn sel(name: &[u8]) -> Sel {
        sel_registerName(name.as_ptr() as *const c_char)
    }

    #[inline]
    unsafe fn msg0_id(obj: Id, s: Sel) -> Id {
        let f: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as *const c_void);
        f(obj, s)
    }

    #[inline]
    unsafe fn msg0_bool(obj: Id, s: Sel) -> bool {
        let f: extern "C" fn(Id, Sel) -> bool = std::mem::transmute(objc_msgSend as *const c_void);
        f(obj, s)
    }

    #[inline]
    unsafe fn msg0_isize(obj: Id, s: Sel) -> isize {
        let f: extern "C" fn(Id, Sel) -> isize = std::mem::transmute(objc_msgSend as *const c_void);
        f(obj, s)
    }

    #[inline]
    unsafe fn msg0_i32(obj: Id, s: Sel) -> i32 {
        let f: extern "C" fn(Id, Sel) -> i32 = std::mem::transmute(objc_msgSend as *const c_void);
        f(obj, s)
    }

    #[inline]
    unsafe fn msg0_usize(obj: Id, s: Sel) -> usize {
        let f: extern "C" fn(Id, Sel) -> usize = std::mem::transmute(objc_msgSend as *const c_void);
        f(obj, s)
    }

    #[inline]
    unsafe fn msg1_usize_id(obj: Id, s: Sel, a: usize) -> Id {
        let f: extern "C" fn(Id, Sel, usize) -> Id =
            std::mem::transmute(objc_msgSend as *const c_void);
        f(obj, s, a)
    }

    #[inline]
    unsafe fn msg1_i32_id(obj: Id, s: Sel, a: i32) -> Id {
        let f: extern "C" fn(Id, Sel, i32) -> Id =
            std::mem::transmute(objc_msgSend as *const c_void);
        f(obj, s, a)
    }

    #[inline]
    unsafe fn msg1_usize_bool(obj: Id, s: Sel, a: usize) -> bool {
        let f: extern "C" fn(Id, Sel, usize) -> bool =
            std::mem::transmute(objc_msgSend as *const c_void);
        f(obj, s, a)
    }

    #[inline]
    unsafe fn msg0_void(obj: Id, s: Sel) {
        let f: extern "C" fn(Id, Sel) = std::mem::transmute(objc_msgSend as *const c_void);
        f(obj, s);
    }

    unsafe fn nsstring_to_string(ns: Id) -> Option<String> {
        if ns.is_null() {
            return None;
        }
        let f: extern "C" fn(Id, Sel) -> *const c_char =
            std::mem::transmute(objc_msgSend as *const c_void);
        let cstr = f(ns, sel(b"UTF8String\0"));
        if cstr.is_null() {
            return None;
        }
        Some(CStr::from_ptr(cstr).to_string_lossy().into_owned())
    }

    /// Renders an `NSImage` into a thread-safe `64×64` RGBA PNG base64 string.
    unsafe fn render_nsimage_png_base64(ns_image: Id) -> Option<String> {
        if ns_image.is_null() {
            return None;
        }

        let mut proposed = CGRect {
            origin: CGPoint { x: 0.0, y: 0.0 },
            size: CGSize {
                width: ICON_PX as f64,
                height: ICON_PX as f64,
            },
        };
        let get_cg: extern "C" fn(Id, Sel, *mut CGRect, Id, Id) -> CGImageRef =
            std::mem::transmute(objc_msgSend as *const c_void);
        let src_cg = get_cg(
            ns_image,
            sel(b"CGImageForProposedRect:context:hints:\0"),
            &mut proposed,
            null_mut(),
            null_mut(),
        );
        if src_cg.is_null() {
            return None;
        }

        let color_space = CGColorSpaceCreateDeviceRGB();
        if color_space.is_null() {
            return None;
        }

        let ctx = CGBitmapContextCreate(
            null_mut(),
            ICON_PX,
            ICON_PX,
            8,
            ICON_PX * 4,
            color_space,
            K_CG_IMAGE_ALPHA_PREMULTIPLIED_LAST | K_CG_BITMAP_BYTE_ORDER_32_BIG,
        );
        CGColorSpaceRelease(color_space);
        if ctx.is_null() {
            return None;
        }

        let target = CGRect {
            origin: CGPoint { x: 0.0, y: 0.0 },
            size: CGSize {
                width: ICON_PX as f64,
                height: ICON_PX as f64,
            },
        };
        CGContextClearRect(ctx, target);
        CGContextDrawImage(ctx, target, src_cg);
        let cg64 = CGBitmapContextCreateImage(ctx);
        CGContextRelease(ctx);
        if cg64.is_null() {
            return None;
        }

        let rep_cls = objc_getClass(b"NSBitmapImageRep\0".as_ptr() as *const c_char);
        if rep_cls.is_null() {
            CGImageRelease(cg64);
            return None;
        }
        let rep_alloc = msg0_id(rep_cls, sel(b"alloc\0"));
        let init_cg: extern "C" fn(Id, Sel, CGImageRef) -> Id =
            std::mem::transmute(objc_msgSend as *const c_void);
        let rep = init_cg(rep_alloc, sel(b"initWithCGImage:\0"), cg64);
        CGImageRelease(cg64);
        if rep.is_null() {
            return None;
        }

        let dict_cls = objc_getClass(b"NSDictionary\0".as_ptr() as *const c_char);
        let empty_dict = msg0_id(dict_cls, sel(b"dictionary\0"));
        let encode: extern "C" fn(Id, Sel, usize, Id) -> Id =
            std::mem::transmute(objc_msgSend as *const c_void);
        let png_data = encode(
            rep,
            sel(b"representationUsingType:properties:\0"),
            NS_BITMAP_IMAGE_FILE_TYPE_PNG,
            empty_dict,
        );

        let result = if !png_data.is_null() {
            let len = msg0_usize(png_data, sel(b"length\0"));
            let bytes_fn: extern "C" fn(Id, Sel) -> *const u8 =
                std::mem::transmute(objc_msgSend as *const c_void);
            let ptr = bytes_fn(png_data, sel(b"bytes\0"));
            if !ptr.is_null() && len > 0 {
                let slice = std::slice::from_raw_parts(ptr, len);
                Some(base64_encode(slice))
            } else {
                None
            }
        } else {
            None
        };

        msg0_void(rep, sel(b"release\0"));
        result
    }

    /// Returns `true` when `target_pid` owns an on-screen layer-0 window matching display bounds.
    unsafe fn is_pid_fullscreen(target_pid: i32) -> bool {
        let list = CGWindowListCopyWindowInfo(
            K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY | K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS,
            0,
        );
        if list.is_null() {
            return false;
        }
        let mut matched = false;
        let count = CFArrayGetCount(list);
        for i in 0..count {
            let dict = CFArrayGetValueAtIndex(list, i) as CFDictionaryRef;
            if dict.is_null() {
                continue;
            }
            let pid_num = CFDictionaryGetValue(dict, kCGWindowOwnerPID as *const c_void) as CFNumberRef;
            if pid_num.is_null() {
                continue;
            }
            let mut win_pid: i32 = 0;
            if !CFNumberGetValue(
                pid_num,
                K_CF_NUMBER_SINT32_TYPE,
                (&mut win_pid as *mut i32) as *mut c_void,
            ) || win_pid != target_pid
            {
                continue;
            }

            let layer_num = CFDictionaryGetValue(dict, kCGWindowLayer as *const c_void) as CFNumberRef;
            if !layer_num.is_null() {
                let mut layer: i64 = 0;
                if CFNumberGetValue(
                    layer_num,
                    K_CF_NUMBER_SINT64_TYPE,
                    (&mut layer as *mut i64) as *mut c_void,
                ) && layer != 0
                {
                    continue;
                }
            }

            let bounds_dict =
                CFDictionaryGetValue(dict, kCGWindowBounds as *const c_void) as CFDictionaryRef;
            if bounds_dict.is_null() {
                continue;
            }
            let mut rect = CGRect::default();
            if !CGRectMakeWithDictionaryRepresentation(bounds_dict, &mut rect) {
                continue;
            }
            if rect.size.width < 200.0 || rect.size.height < 200.0 {
                continue;
            }

            let mut display_id = CGMainDisplayID();
            let mut hit: u32 = 0;
            let mut hit_count: u32 = 0;
            if CGGetDisplaysWithRect(rect, 1, &mut hit, &mut hit_count) == 0 && hit_count > 0 {
                display_id = hit;
            }
            let db = CGDisplayBounds(display_id);
            if (rect.origin.x - db.origin.x).abs() <= 4.0
                && (rect.origin.y - db.origin.y).abs() <= 4.0
                && (rect.size.width - db.size.width).abs() <= 4.0
                && (rect.size.height - db.size.height).abs() <= 4.0
            {
                matched = true;
                break;
            }
        }
        CFRelease(list as CFTypeRef);
        matched
    }

    /// Thread-safe running app enumerator and cached `64×64` PNG icon provider.
    #[derive(Default)]
    pub struct MacAppManager {
        icon_cache: Mutex<HashMap<String, String>>,
    }

    impl MacAppManager {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn list_running_apps(&self) -> Vec<AppEntry> {
            let mut apps = Vec::new();
            unsafe {
                let pool = objc_autoreleasePoolPush();
                let ws_cls = objc_getClass(b"NSWorkspace\0".as_ptr() as *const c_char);
                if !ws_cls.is_null() {
                    let ws = msg0_id(ws_cls, sel(b"sharedWorkspace\0"));
                    if !ws.is_null() {
                        let running = msg0_id(ws, sel(b"runningApplications\0"));
                        if !running.is_null() {
                            let count = msg0_usize(running, sel(b"count\0"));
                            let s_obj_at = sel(b"objectAtIndex:\0");
                            let s_policy = sel(b"activationPolicy\0");
                            let s_term = sel(b"isTerminated\0");
                            let s_pid = sel(b"processIdentifier\0");
                            let s_active = sel(b"isActive\0");
                            let s_name = sel(b"localizedName\0");
                            let s_bundle = sel(b"bundleIdentifier\0");
                            let s_icon = sel(b"icon\0");

                            for i in 0..count {
                                let app = msg1_usize_id(running, s_obj_at, i);
                                if app.is_null() {
                                    continue;
                                }
                                if msg0_isize(app, s_policy) != NS_ACTIVATION_POLICY_REGULAR {
                                    continue;
                                }
                                if msg0_bool(app, s_term) {
                                    continue;
                                }
                                let pid_raw = msg0_i32(app, s_pid);
                                if pid_raw <= 0 {
                                    continue;
                                }
                                let pid = pid_raw as u32;
                                let is_active = msg0_bool(app, s_active);
                                let bundle_id = nsstring_to_string(msg0_id(app, s_bundle))
                                    .unwrap_or_else(|| format!("pid:{pid}"));
                                let name = nsstring_to_string(msg0_id(app, s_name))
                                    .unwrap_or_else(|| bundle_id.clone());

                                let cached_icon = self
                                    .icon_cache
                                    .lock()
                                    .ok()
                                    .and_then(|c| c.get(&bundle_id).cloned());

                                let icon_png_base64 = match cached_icon {
                                    Some(hit) => Some(hit),
                                    None => {
                                        let img = msg0_id(app, s_icon);
                                        let rendered = render_nsimage_png_base64(img);
                                        if let Some(ref b64) = rendered {
                                            if let Ok(mut c) = self.icon_cache.lock() {
                                                c.insert(bundle_id.clone(), b64.clone());
                                            }
                                        }
                                        rendered
                                    }
                                };

                                apps.push(AppEntry {
                                    id: format!("{bundle_id}#{pid}"),
                                    name,
                                    pid,
                                    is_active,
                                    icon_png_base64,
                                });
                            }
                        }
                    }
                }
                objc_autoreleasePoolPop(pool);
            }

            // Stable deterministic order by PID so icons never jump between glider opens.
            apps.sort_by_key(|a| a.pid);
            apps
        }

        pub fn prewarm_icons(&self) {
            let _ = self.list_running_apps();
        }

        pub fn foreground_app(&self) -> Option<ForegroundAppInfo> {
            unsafe {
                let pool = objc_autoreleasePoolPush();
                let result = (|| {
                    let ws_cls = objc_getClass(b"NSWorkspace\0".as_ptr() as *const c_char);
                    if ws_cls.is_null() {
                        return None;
                    }
                    let ws = msg0_id(ws_cls, sel(b"sharedWorkspace\0"));
                    if ws.is_null() {
                        return None;
                    }
                    let app = msg0_id(ws, sel(b"frontmostApplication\0"));
                    if app.is_null() {
                        return None;
                    }
                    let pid_raw = msg0_i32(app, sel(b"processIdentifier\0"));
                    if pid_raw <= 0 {
                        return None;
                    }
                    let pid = pid_raw as u32;
                    let localized = nsstring_to_string(msg0_id(app, sel(b"localizedName\0")));
                    let bundle = nsstring_to_string(msg0_id(app, sel(b"bundleIdentifier\0")));
                    let identifier = bundle
                        .clone()
                        .or_else(|| localized.clone())
                        .unwrap_or_else(|| format!("pid:{pid}"));
                    let name = localized.unwrap_or_else(|| identifier.clone());
                    let is_fullscreen = is_pid_fullscreen(pid_raw);

                    Some(ForegroundAppInfo {
                        name,
                        identifier,
                        pid,
                        is_fullscreen,
                    })
                })();
                objc_autoreleasePoolPop(pool);
                result
            }
        }

        pub fn activate_app(&self, pid: u32) -> Result<(), String> {
            unsafe {
                let pool = objc_autoreleasePoolPush();
                let cls =
                    objc_getClass(b"NSRunningApplication\0".as_ptr() as *const c_char);
                let result = if cls.is_null() {
                    Err("NSRunningApplication unavailable".into())
                } else {
                    let app = msg1_i32_id(
                        cls,
                        sel(b"runningApplicationWithProcessIdentifier:\0"),
                        pid as i32,
                    );
                    if app.is_null() {
                        Err(format!("app pid {pid} is no longer running"))
                    } else {
                        if msg0_bool(app, sel(b"isHidden\0")) {
                            let _ = msg0_bool(app, sel(b"unhide\0"));
                        }
                        let ok = msg1_usize_bool(
                            app,
                            sel(b"activateWithOptions:\0"),
                            NS_ACTIVATE_ALL_WINDOWS_AND_IGNORE_OTHERS,
                        );
                        if ok {
                            Ok(())
                        } else {
                            Err(format!("activateWithOptions returned false for pid {pid}"))
                        }
                    }
                };
                objc_autoreleasePoolPop(pool);
                result
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_encodes_rfc4648_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"Glide!"), "R2xpZGUh");
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "Requires active macOS desktop session"]
    fn probe_live_running_apps() {
        let mgr = macos::MacAppManager::new();
        let apps = mgr.list_running_apps();
        println!("LIVE_RUNNING_APPS={}", apps.len());
        for a in &apps {
            println!(
                "  app: name={:?} pid={} active={} icon_b64_len={}",
                a.name,
                a.pid,
                a.is_active,
                a.icon_png_base64.as_ref().map_or(0, |s| s.len())
            );
        }
        assert!(!apps.is_empty(), "expected at least one running GUI app");
    }
}
