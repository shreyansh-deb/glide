//! Live read-only macOS `MultitouchSupport.framework` telemetry backend.
//!
//! Dynamically loads `/System/Library/PrivateFrameworks/MultitouchSupport.framework/MultitouchSupport`
//! at runtime via `dlopen` / `dlsym` so builds work on macOS 12+ Command Line Tools without
//! requiring private `.tbd` stubs. On non-macOS targets a harmless stub compiles so Windows
//! builds remain unaffected.

use glide_engine::{classify_mm, PadDimensionsMm, TouchContact, ZoneConfig};

pub mod apps;
pub mod os_control;
pub use os_control::MacOsController;

/// 2D floating-point coordinate or velocity vector matching `MultitouchSupport`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MTPoint {
    pub x: f32,
    pub y: f32,
}

/// Position and velocity pair in `MTTouch`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MTReadout {
    pub pos: MTPoint,
    pub vel: MTPoint,
}

/// Exact 64-bit `MTTouch` layout (96 bytes) emitted by `MultitouchSupport.framework`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MTTouch {
    pub frame: i32,
    pub timestamp: f64,
    pub identifier: i32,
    pub state: i32,
    pub finger_id: i32,
    pub hand_id: i32,
    pub normalized: MTReadout,
    pub size: f32,
    pub zero1: i32,
    pub angle: f32,
    pub major_axis: f32,
    pub minor_axis: f32,
    pub absolute_vector: MTReadout,
    pub zero2: [i32; 2],
    pub density: f32,
}

/// Returns `true` for active touching/dragging/lingering states (`3, 4, 5`).
/// Ignores hover, start-range, lift, and out-of-range states (`0, 1, 2, 6, 7`).
pub fn is_active_touch_state(state: i32) -> bool {
    matches!(state, 3 | 4 | 5)
}

/// Converts raw `MTDeviceGetSensorSurfaceDimensions` integers into millimeters.
/// Apple reports hundredths of a millimeter (e.g. `~16000 × 10000` on a 16-inch MacBook Pro).
pub fn decode_sensor_dimensions_mm(w_raw: i32, h_raw: i32) -> PadDimensionsMm {
    if w_raw > 500 && h_raw > 500 {
        let w = (w_raw as f32) / 100.0;
        let h = (h_raw as f32) / 100.0;
        if w.is_finite() && h.is_finite() && (20.0..=500.0).contains(&w) && (20.0..=400.0).contains(&h)
        {
            return PadDimensionsMm {
                width_mm: w,
                height_mm: h,
                is_estimated: false,
            };
        }
    } else if (50..=300).contains(&w_raw) && (30..=250).contains(&h_raw) {
        return PadDimensionsMm {
            width_mm: w_raw as f32,
            height_mm: h_raw as f32,
            is_estimated: false,
        };
    }

    PadDimensionsMm::default()
}

/// Converts a single `MTTouch` sample into a Glide [`TouchContact`], flipping macOS's
/// bottom-left normalized Y origin into Glide's top-left origin.
pub fn convert_touch(
    touch: &MTTouch,
    dims: PadDimensionsMm,
    zone_cfg: &ZoneConfig,
) -> Option<TouchContact> {
    if !is_active_touch_state(touch.state) {
        return None;
    }

    let x_norm = touch.normalized.pos.x.clamp(0.0, 1.0);
    let y_norm = (1.0 - touch.normalized.pos.y).clamp(0.0, 1.0);
    let x_mm = x_norm * dims.width_mm;
    let y_mm = y_norm * dims.height_mm;
    let width_mm = touch.minor_axis.clamp(0.0, 45.0);
    let height_mm = touch.major_axis.clamp(0.0, 45.0);
    let confidence = !(touch.major_axis > 22.0 || touch.size > 2.6);
    let zone = classify_mm(x_mm, y_mm, dims, zone_cfg);

    Some(TouchContact {
        id: touch.identifier.max(0) as u32,
        x_norm,
        y_norm,
        x_mm,
        y_mm,
        width_mm,
        height_mm,
        confidence,
        tip_down: true,
        zone,
    })
}

/// Exponential moving average sample-rate estimator using `f64` second timestamps.
#[derive(Debug, Clone)]
pub struct MacHzTracker {
    last_timestamp_s: Option<f64>,
    ema_hz: f32,
    alpha: f32,
}

impl Default for MacHzTracker {
    fn default() -> Self {
        Self::new(0.15)
    }
}

impl MacHzTracker {
    pub fn new(alpha: f32) -> Self {
        Self {
            last_timestamp_s: None,
            ema_hz: 0.0,
            alpha: alpha.clamp(0.01, 1.0),
        }
    }

    pub fn record(&mut self, timestamp_s: f64) -> f32 {
        if timestamp_s.is_finite() {
            if let Some(prev) = self.last_timestamp_s {
                let dt = timestamp_s - prev;
                // Ignore duplicate timestamps and idle gaps > 250 ms.
                if dt > 0.0005 && dt <= 0.25 {
                    let instant_hz = (1.0 / dt) as f32;
                    let clamped = instant_hz.clamp(1.0, 1000.0);
                    if self.ema_hz <= 0.0 {
                        self.ema_hz = clamped;
                    } else {
                        self.ema_hz = self.alpha * clamped + (1.0 - self.alpha) * self.ema_hz;
                    }
                }
            }
            self.last_timestamp_s = Some(timestamp_s);
        }
        self.ema_hz
    }

    pub fn current_hz(&self) -> f32 {
        self.ema_hz
    }
}

// ---------------------------------------------------------------------------
// macOS live implementation (runtime dlopen / dlsym)
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
mod macos {
    use std::collections::HashMap;
    use std::ffi::{c_char, c_void};
    use std::mem::{size_of, transmute_copy};
    use std::sync::{Arc, Mutex, RwLock};
    use std::time::Instant;

    use glide_engine::{
        DeviceInfo, FrameSink, PadDimensionsMm, TouchFrame, TrackpadBackend, ZoneConfig,
    };

    use super::{convert_touch, decode_sensor_dimensions_mm, MTTouch, MacHzTracker};

    type MTDeviceRef = *mut c_void;
    type CFArrayRef = *const c_void;
    type CFTypeRef = *const c_void;
    type CFIndex = isize;

    type MTFrameCallback =
        extern "C" fn(device: MTDeviceRef, data: *const MTTouch, n_fingers: i32, timestamp: f64, frame: i32) -> i32;

    type FnDeviceCreateList = unsafe extern "C" fn() -> CFArrayRef;
    type FnDeviceCreateDefault = unsafe extern "C" fn() -> MTDeviceRef;
    type FnDeviceStart = unsafe extern "C" fn(device: MTDeviceRef, mode: i32) -> i32;
    type FnDeviceStop = unsafe extern "C" fn(device: MTDeviceRef) -> i32;
    type FnRegisterCallback =
        unsafe extern "C" fn(device: MTDeviceRef, callback: MTFrameCallback);
    type FnUnregisterCallback =
        unsafe extern "C" fn(device: MTDeviceRef, callback: MTFrameCallback);
    type FnGetSurfaceDimensions =
        unsafe extern "C" fn(device: MTDeviceRef, width: *mut i32, height: *mut i32) -> i32;
    type FnIsBuiltIn = unsafe extern "C" fn(device: MTDeviceRef) -> bool;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFArrayGetCount(the_array: CFArrayRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: CFIndex) -> *const c_void;
        fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
        fn CFRelease(cf: CFTypeRef);
    }

    const FRAMEWORK_PATH: &[u8] =
        b"/System/Library/PrivateFrameworks/MultitouchSupport.framework/MultitouchSupport\0";
    const MAX_FINGERS_GUARD: usize = 32;

    struct MultitouchApi {
        _handle: *mut c_void,
        create_list: Option<FnDeviceCreateList>,
        create_default: Option<FnDeviceCreateDefault>,
        start: FnDeviceStart,
        stop: FnDeviceStop,
        register_callback: FnRegisterCallback,
        unregister_callback: FnUnregisterCallback,
        get_surface_dimensions: Option<FnGetSurfaceDimensions>,
        is_built_in: Option<FnIsBuiltIn>,
    }

    // Raw dlsym function pointers are immutable process-wide code addresses.
    unsafe impl Send for MultitouchApi {}
    unsafe impl Sync for MultitouchApi {}

    unsafe fn load_sym<T: Copy>(handle: *mut c_void, name: &[u8]) -> Option<T> {
        debug_assert_eq!(size_of::<T>(), size_of::<*mut c_void>());
        let ptr = libc::dlsym(handle, name.as_ptr() as *const c_char);
        if ptr.is_null() {
            None
        } else {
            Some(transmute_copy::<*mut c_void, T>(&ptr))
        }
    }

    impl MultitouchApi {
        fn load() -> Result<Self, String> {
            unsafe {
                let handle = libc::dlopen(
                    FRAMEWORK_PATH.as_ptr() as *const c_char,
                    libc::RTLD_NOW | libc::RTLD_LOCAL,
                );
                if handle.is_null() {
                    let err_ptr = libc::dlerror();
                    let err_msg = if err_ptr.is_null() {
                        "unknown dlopen error".to_string()
                    } else {
                        std::ffi::CStr::from_ptr(err_ptr)
                            .to_string_lossy()
                            .into_owned()
                    };
                    return Err(format!("failed to load MultitouchSupport.framework: {err_msg}"));
                }

                let start: FnDeviceStart = load_sym(handle, b"MTDeviceStart\0")
                    .ok_or_else(|| "missing symbol MTDeviceStart".to_string())?;
                let stop: FnDeviceStop = load_sym(handle, b"MTDeviceStop\0")
                    .ok_or_else(|| "missing symbol MTDeviceStop".to_string())?;
                let register_callback: FnRegisterCallback =
                    load_sym(handle, b"MTRegisterContactFrameCallback\0")
                        .ok_or_else(|| "missing symbol MTRegisterContactFrameCallback".to_string())?;
                let unregister_callback: FnUnregisterCallback =
                    load_sym(handle, b"MTUnregisterContactFrameCallback\0")
                        .ok_or_else(|| "missing symbol MTUnregisterContactFrameCallback".to_string())?;

                let create_list = load_sym(handle, b"MTDeviceCreateList\0");
                let create_default = load_sym(handle, b"MTDeviceCreateDefault\0");
                if create_list.is_none() && create_default.is_none() {
                    return Err("missing both MTDeviceCreateList and MTDeviceCreateDefault".into());
                }

                let get_surface_dimensions =
                    load_sym(handle, b"MTDeviceGetSensorSurfaceDimensions\0");
                let is_built_in = load_sym(handle, b"MTDeviceIsBuiltIn\0");

                Ok(Self {
                    _handle: handle,
                    create_list,
                    create_default,
                    start,
                    stop,
                    register_callback,
                    unregister_callback,
                    get_surface_dimensions,
                    is_built_in,
                })
            }
        }
    }

    struct CallbackContext {
        sink: FrameSink,
        zone_config: Arc<RwLock<ZoneConfig>>,
        device_dims: HashMap<usize, PadDimensionsMm>,
        default_dims: PadDimensionsMm,
        hz_tracker: Mutex<MacHzTracker>,
        epoch: Instant,
    }

    static ACTIVE_CONTEXT: RwLock<Option<Arc<CallbackContext>>> = RwLock::new(None);

    extern "C" fn mt_frame_callback(
        device: MTDeviceRef,
        data: *const MTTouch,
        n_fingers: i32,
        timestamp: f64,
        frame: i32,
    ) -> i32 {
        let ctx = {
            let Ok(guard) = ACTIVE_CONTEXT.try_read() else {
                return 0;
            };
            match guard.as_ref() {
                Some(c) => Arc::clone(c),
                None => return 0,
            }
        };

        let dims = ctx
            .device_dims
            .get(&(device as usize))
            .copied()
            .unwrap_or(ctx.default_dims);

        let zone_cfg = ctx
            .zone_config
            .try_read()
            .map(|g| *g)
            .unwrap_or_default();

        let hz = ctx
            .hz_tracker
            .try_lock()
            .map(|mut tracker| tracker.record(timestamp))
            .unwrap_or(0.0);

        let mut contacts = Vec::new();
        if !data.is_null() && n_fingers > 0 {
            let count = (n_fingers as usize).min(MAX_FINGERS_GUARD);
            let touches = unsafe { std::slice::from_raw_parts(data, count) };
            contacts.reserve(count);
            for t in touches {
                if let Some(c) = convert_touch(t, dims, &zone_cfg) {
                    contacts.push(c);
                }
            }
        }

        let touch_frame = TouchFrame {
            timestamp_ms: ctx.epoch.elapsed().as_millis() as u64,
            scan_time: frame.max(0) as u32,
            contacts,
            hz,
        };

        // Always emit (including empty contact frames) so finger lifts clear instantly.
        ctx.sink.push(touch_frame);
        0
    }

    /// Live macOS `MultitouchSupport.framework` telemetry backend.
    pub struct MacTrackpadBackend {
        zone_config: Arc<RwLock<ZoneConfig>>,
        device_info: Arc<RwLock<DeviceInfo>>,
        api: Option<MultitouchApi>,
        devices: Vec<usize>,
    }

    impl MacTrackpadBackend {
        pub fn new(initial_zone_config: ZoneConfig) -> Self {
            let device_info = DeviceInfo {
                connected: false,
                device_name: "Scanning macOS Multitouch devices…".into(),
                dimensions_mm: PadDimensionsMm::default(),
                max_contacts: 0,
                backend: "macOS MultitouchSupport".into(),
                diagnostic_hint: None,
            };

            Self {
                zone_config: Arc::new(RwLock::new(initial_zone_config)),
                device_info: Arc::new(RwLock::new(device_info)),
                api: None,
                devices: Vec::new(),
            }
        }

        fn discover_devices(api: &MultitouchApi) -> Vec<(MTDeviceRef, bool)> {
            let mut found = Vec::new();

            if let Some(create_list) = api.create_list {
                unsafe {
                    let list = create_list();
                    if !list.is_null() {
                        let count = CFArrayGetCount(list);
                        for idx in 0..count {
                            let dev = CFArrayGetValueAtIndex(list, idx) as MTDeviceRef;
                            if !dev.is_null() {
                                CFRetain(dev);
                                let built_in = api
                                    .is_built_in
                                    .map(|f| f(dev))
                                    .unwrap_or(false);
                                found.push((dev, built_in));
                            }
                        }
                        CFRelease(list);
                    }
                }
            }

            if found.is_empty() {
                if let Some(create_default) = api.create_default {
                    unsafe {
                        let dev = create_default();
                        if !dev.is_null() {
                            let built_in = api
                                .is_built_in
                                .map(|f| f(dev))
                                .unwrap_or(true);
                            found.push((dev, built_in));
                        }
                    }
                }
            }

            // Prefer built-in trackpad(s) when multiple multitouch devices exist.
            let has_built_in = found.iter().any(|(_, bi)| *bi);
            if has_built_in {
                let mut released = Vec::new();
                found.retain(|(dev, bi)| {
                    if *bi {
                        true
                    } else {
                        released.push(*dev);
                        false
                    }
                });
                unsafe {
                    for dev in released {
                        CFRelease(dev);
                    }
                }
            }

            found
        }

        fn query_dims(api: &MultitouchApi, device: MTDeviceRef) -> PadDimensionsMm {
            let Some(get_dims) = api.get_surface_dimensions else {
                return PadDimensionsMm::default();
            };
            let mut w_raw: i32 = 0;
            let mut h_raw: i32 = 0;
            unsafe {
                let _ = get_dims(device, &mut w_raw, &mut h_raw);
            }
            decode_sensor_dimensions_mm(w_raw, h_raw)
        }
    }

    impl Default for MacTrackpadBackend {
        fn default() -> Self {
            Self::new(ZoneConfig::default())
        }
    }

    impl TrackpadBackend for MacTrackpadBackend {
        fn start(&mut self, sink: FrameSink) -> Result<(), String> {
            if !self.devices.is_empty() {
                return Ok(());
            }

            let api = match self.api.take() {
                Some(a) => a,
                None => match MultitouchApi::load() {
                    Ok(a) => a,
                    Err(err) => {
                        if let Ok(mut info) = self.device_info.write() {
                            info.connected = false;
                            info.diagnostic_hint = Some(err.clone());
                        }
                        return Err(err);
                    }
                },
            };

            let discovered = Self::discover_devices(&api);
            if discovered.is_empty() {
                let msg = "No macOS multitouch trackpad devices found.".to_string();
                if let Ok(mut info) = self.device_info.write() {
                    info.connected = false;
                    info.diagnostic_hint = Some(msg.clone());
                }
                self.api = Some(api);
                return Err(msg);
            }

            let mut device_dims = HashMap::new();
            let mut primary_dims = PadDimensionsMm::default();
            let mut any_built_in = false;
            for (idx, (dev, built_in)) in discovered.iter().enumerate() {
                let dims = Self::query_dims(&api, *dev);
                if idx == 0 {
                    primary_dims = dims;
                }
                if *built_in {
                    any_built_in = true;
                }
                device_dims.insert(*dev as usize, dims);
            }

            let ctx = Arc::new(CallbackContext {
                sink,
                zone_config: Arc::clone(&self.zone_config),
                device_dims,
                default_dims: primary_dims,
                hz_tracker: Mutex::new(MacHzTracker::default()),
                epoch: Instant::now(),
            });

            if let Ok(mut slot) = ACTIVE_CONTEXT.write() {
                *slot = Some(ctx);
            }

            let mut started = Vec::with_capacity(discovered.len());
            for (dev, _built_in) in discovered {
                unsafe {
                    (api.register_callback)(dev, mt_frame_callback);
                    let _ = (api.start)(dev, 0);
                }
                started.push(dev as usize);
            }

            let dev_count = started.len();
            let device_name = if any_built_in {
                "Apple Built-in Force Touch Trackpad".to_string()
            } else if dev_count == 1 {
                "Apple Multitouch Trackpad".to_string()
            } else {
                format!("Apple Multitouch Devices ({dev_count} active)")
            };

            if let Ok(mut info) = self.device_info.write() {
                info.connected = true;
                info.device_name = device_name;
                info.dimensions_mm = primary_dims;
                info.max_contacts = 11;
                info.backend = "macOS MultitouchSupport".into();
                info.diagnostic_hint = if primary_dims.is_estimated {
                    Some(
                        "MTDeviceGetSensorSurfaceDimensions omitted valid extents; using estimated 160 × 100 mm."
                            .into(),
                    )
                } else if dev_count > 1 {
                    Some(format!("Listening to {dev_count} multitouch surfaces via runtime dlopen."))
                } else {
                    Some("Streaming read-only frames via runtime dlopen (bottom-left Y flipped to top-left).".into())
                };
            }

            self.devices = started;
            self.api = Some(api);
            Ok(())
        }

        fn stop(&mut self) {
            if let Some(api) = &self.api {
                for raw_dev in self.devices.drain(..) {
                    let dev = raw_dev as MTDeviceRef;
                    unsafe {
                        (api.unregister_callback)(dev, mt_frame_callback);
                        let _ = (api.stop)(dev);
                        CFRelease(dev);
                    }
                }
            } else {
                self.devices.clear();
            }

            if let Ok(mut slot) = ACTIVE_CONTEXT.write() {
                *slot = None;
            }
        }

        fn device_info(&self) -> DeviceInfo {
            self.device_info
                .read()
                .map(|g| g.clone())
                .unwrap_or_else(|_| DeviceInfo {
                    connected: false,
                    device_name: "State lock error".into(),
                    dimensions_mm: PadDimensionsMm::default(),
                    max_contacts: 0,
                    backend: "macOS MultitouchSupport".into(),
                    diagnostic_hint: None,
                })
        }

        fn update_zone_config(&self, config: ZoneConfig) {
            if let Ok(mut guard) = self.zone_config.write() {
                *guard = config;
            }
        }

        fn zone_config(&self) -> ZoneConfig {
            self.zone_config
                .read()
                .map(|g| *g)
                .unwrap_or_default()
        }
    }

    impl Drop for MacTrackpadBackend {
        fn drop(&mut self) {
            self.stop();
        }
    }
}

#[cfg(target_os = "macos")]
pub use macos::MacTrackpadBackend;

// ---------------------------------------------------------------------------
// Non-macOS stub so Windows/Linux builds compile cleanly without macOS APIs
// ---------------------------------------------------------------------------

#[cfg(not(target_os = "macos"))]
mod stub {
    use std::sync::{Arc, RwLock};

    use glide_engine::{DeviceInfo, FrameSink, PadDimensionsMm, TrackpadBackend, ZoneConfig};

    pub struct MacTrackpadBackend {
        zone_config: Arc<RwLock<ZoneConfig>>,
    }

    impl MacTrackpadBackend {
        pub fn new(initial_zone_config: ZoneConfig) -> Self {
            Self {
                zone_config: Arc::new(RwLock::new(initial_zone_config)),
            }
        }
    }

    impl Default for MacTrackpadBackend {
        fn default() -> Self {
            Self::new(ZoneConfig::default())
        }
    }

    impl TrackpadBackend for MacTrackpadBackend {
        fn start(&mut self, _sink: FrameSink) -> Result<(), String> {
            Ok(())
        }

        fn stop(&mut self) {}

        fn device_info(&self) -> DeviceInfo {
            DeviceInfo {
                connected: false,
                device_name: "macOS Multitouch Backend (Unavailable on this OS)".into(),
                dimensions_mm: PadDimensionsMm::default(),
                max_contacts: 0,
                backend: "platform-mac (stub)".into(),
                diagnostic_hint: Some("Run on macOS to ingest MultitouchSupport frames.".into()),
            }
        }

        fn update_zone_config(&self, config: ZoneConfig) {
            if let Ok(mut guard) = self.zone_config.write() {
                *guard = config;
            }
        }

        fn zone_config(&self) -> ZoneConfig {
            self.zone_config
                .read()
                .map(|g| *g)
                .unwrap_or_default()
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub use stub::MacTrackpadBackend;

#[cfg(test)]
mod tests {
    use std::mem::{offset_of, size_of};

    use glide_engine::ZoneId;

    use super::*;

    #[test]
    fn mt_touch_matches_64bit_abi_layout() {
        assert_eq!(size_of::<MTPoint>(), 8);
        assert_eq!(size_of::<MTReadout>(), 16);
        assert_eq!(size_of::<MTTouch>(), 96);
        assert_eq!(offset_of!(MTTouch, timestamp), 8);
        assert_eq!(offset_of!(MTTouch, normalized), 32);
        assert_eq!(offset_of!(MTTouch, size), 48);
        assert_eq!(offset_of!(MTTouch, major_axis), 60);
        assert_eq!(offset_of!(MTTouch, minor_axis), 64);
        assert_eq!(offset_of!(MTTouch, absolute_vector), 68);
        assert_eq!(offset_of!(MTTouch, density), 92);
    }

    #[test]
    fn decodes_apple_sensor_dimensions_mm() {
        let mbp16 = decode_sensor_dimensions_mm(16000, 10000);
        assert_eq!(mbp16.width_mm, 160.0);
        assert_eq!(mbp16.height_mm, 100.0);
        assert!(!mbp16.is_estimated);

        let direct = decode_sensor_dimensions_mm(155, 98);
        assert_eq!(direct.width_mm, 155.0);
        assert_eq!(direct.height_mm, 98.0);
        assert!(!direct.is_estimated);

        let fallback = decode_sensor_dimensions_mm(0, 0);
        assert_eq!(fallback, PadDimensionsMm::default());
        assert!(fallback.is_estimated);
    }

    #[test]
    fn flips_bottom_left_y_origin_and_classifies_zones() {
        let dims = PadDimensionsMm {
            width_mm: 160.0,
            height_mm: 100.0,
            is_estimated: false,
        };
        let cfg = ZoneConfig::default();

        // Top rail in macOS coordinates has normalized y near 1.0
        let top_touch = MTTouch {
            identifier: 7,
            state: 4,
            normalized: MTReadout {
                pos: MTPoint { x: 0.5, y: 0.96 },
                vel: MTPoint::default(),
            },
            size: 1.2,
            major_axis: 11.0,
            minor_axis: 9.0,
            ..Default::default()
        };
        let c = convert_touch(&top_touch, dims, &cfg).expect("active state 4");
        assert!((c.y_norm - 0.04).abs() < 1e-5);
        assert!((c.y_mm - 4.0).abs() < 1e-3);
        assert_eq!(c.zone, ZoneId::TopRail);
        assert!(c.confidence);
        assert_eq!(c.id, 7);
        assert!((c.width_mm - 9.0).abs() < 1e-5);
        assert!((c.height_mm - 11.0).abs() < 1e-5);

        // Centered bottom strip in macOS coordinates (y near 0.0) maps to BottomGlider
        let bottom_touch = MTTouch {
            state: 3,
            normalized: MTReadout {
                pos: MTPoint { x: 0.5, y: 0.05 },
                vel: MTPoint::default(),
            },
            ..Default::default()
        };
        let cb = convert_touch(&bottom_touch, dims, &cfg).expect("active state 3");
        assert!((cb.y_norm - 0.95).abs() < 1e-5);
        assert_eq!(cb.zone, ZoneId::BottomGlider);

        // Outer bottom corner guard (x = 12.8 mm < 16 mm) stays BottomSafe
        let bottom_corner = MTTouch {
            state: 3,
            normalized: MTReadout {
                pos: MTPoint { x: 0.08, y: 0.05 },
                vel: MTPoint::default(),
            },
            ..Default::default()
        };
        let cc = convert_touch(&bottom_corner, dims, &cfg).expect("active state 3");
        assert_eq!(cc.zone, ZoneId::BottomSafe);
    }

    #[test]
    fn filters_inactive_states_and_flags_palms() {
        let dims = PadDimensionsMm::default();
        let cfg = ZoneConfig::default();

        for inactive in [0, 1, 2, 6, 7] {
            let t = MTTouch {
                state: inactive,
                ..Default::default()
            };
            assert!(convert_touch(&t, dims, &cfg).is_none());
        }

        for active in [3, 4, 5] {
            let t = MTTouch {
                state: active,
                normalized: MTReadout {
                    pos: MTPoint { x: 0.5, y: 0.5 },
                    vel: MTPoint::default(),
                },
                ..Default::default()
            };
            assert!(convert_touch(&t, dims, &cfg).is_some());
        }

        let wide_palm = MTTouch {
            state: 4,
            major_axis: 28.0,
            minor_axis: 19.0,
            size: 1.5,
            normalized: MTReadout {
                pos: MTPoint { x: 0.5, y: 0.5 },
                vel: MTPoint::default(),
            },
            ..Default::default()
        };
        assert!(!convert_touch(&wide_palm, dims, &cfg).unwrap().confidence);

        let large_size_palm = MTTouch {
            state: 4,
            major_axis: 14.0,
            size: 3.1,
            normalized: MTReadout {
                pos: MTPoint { x: 0.5, y: 0.5 },
                vel: MTPoint::default(),
            },
            ..Default::default()
        };
        assert!(!convert_touch(&large_size_palm, dims, &cfg).unwrap().confidence);
    }

    #[test]
    fn hz_tracker_smooths_125hz_and_ignores_idle_gaps() {
        let mut tracker = MacHzTracker::new(0.2);
        let mut t = 100.0;
        for _ in 0..20 {
            tracker.record(t);
            t += 0.008; // 125 Hz
        }
        assert!((tracker.current_hz() - 125.0).abs() < 1.0);

        // Long idle gap (> 250 ms) leaves EMA steady
        t += 4.0;
        assert!((tracker.record(t) - 125.0).abs() < 1.0);
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "Requires physical macOS multitouch hardware"]
    fn probe_live_macos_trackpad() {
        use glide_engine::{create_frame_channel, TrackpadBackend};

        let (sink, rx) = create_frame_channel(4);
        let mut backend = MacTrackpadBackend::default();
        backend.start(sink).expect("MultitouchSupport start failed");
        let info = backend.device_info();
        println!("LIVE_DEVICE_INFO={info:#?}");
        assert!(info.connected, "expected connected multitouch trackpad");
        std::thread::sleep(std::time::Duration::from_millis(200));
        let received = rx.try_iter().count();
        println!("LIVE_FRAMES_IN_200MS={received}");
        backend.stop();

        use glide_engine::OsController;
        let os = MacOsController::new();
        println!("LIVE_BRIGHTNESS={:?}", os.get_brightness());
        println!("LIVE_VOLUME={:?}", os.get_volume());
        println!("LIVE_PERMISSION={:?}", os.permission_status());
        os.shutdown();
    }
}
