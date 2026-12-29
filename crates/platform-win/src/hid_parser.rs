//! HID descriptor unit math, multi-packet frame assembly, EMA frame-rate tracking,
//! and (on Windows) `PreparsedData` parsing for Precision Touchpad Raw Input reports.

use glide_engine::{classify_mm, PadDimensionsMm, TouchContact, TouchFrame, ZoneConfig};

// Standard HID Usage Pages
pub const USAGE_PAGE_GENERIC_DESKTOP: u16 = 0x01;
pub const USAGE_PAGE_DIGITIZER: u16 = 0x0D;

// Generic Desktop usages
pub const USAGE_X: u16 = 0x30;
pub const USAGE_Y: u16 = 0x31;

// Digitizer usages
pub const USAGE_TOUCH_PAD: u16 = 0x05;
pub const USAGE_TIP_SWITCH: u16 = 0x42;
pub const USAGE_CONFIDENCE: u16 = 0x47;
pub const USAGE_WIDTH: u16 = 0x48;
pub const USAGE_HEIGHT: u16 = 0x49;
pub const USAGE_CONTACT_ID: u16 = 0x51;
pub const USAGE_CONTACT_COUNT: u16 = 0x54;
pub const USAGE_SCAN_TIME: u16 = 0x56;

/// Value range and unit metadata for a single HID value usage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AxisCaps {
    pub link_collection: u16,
    pub bit_size: u16,
    pub logical_min: i32,
    pub logical_max: i32,
    pub physical_min: i32,
    pub physical_max: i32,
    pub units: u32,
    pub units_exp: u32,
}

impl AxisCaps {
    /// Returns the physical span in millimeters when valid SI/English linear units are present.
    pub fn physical_span_mm(&self) -> Option<f32> {
        decode_hid_unit_to_mm(
            self.physical_min,
            self.physical_max,
            self.units,
            self.units_exp,
        )
    }

    /// Returns millimeters per logical count (for contact width/height scaling).
    pub fn mm_per_logical(&self, fallback_span_mm: f32) -> f32 {
        let logical_span = (self.logical_max as f64 - self.logical_min as f64).max(1.0);
        let span_mm = self.physical_span_mm().unwrap_or(fallback_span_mm) as f64;
        (span_mm / logical_span) as f32
    }

    /// Normalizes a decoded logical value into `0.0..=1.0`.
    pub fn normalize(&self, logical_value: i32) -> f32 {
        let span = (self.logical_max as f64 - self.logical_min as f64).max(1.0);
        ((logical_value as f64 - self.logical_min as f64) / span).clamp(0.0, 1.0) as f32
    }
}

/// Sign-extends a raw HID bit-packed integer when `LogicalMin < 0`.
pub fn sign_extend(raw: u32, bit_size: u16, is_signed: bool) -> i32 {
    if !is_signed || bit_size == 0 || bit_size >= 32 {
        return raw as i32;
    }
    let sign_bit = 1u32 << (bit_size - 1);
    if (raw & sign_bit) != 0 {
        let mask = !((1u32 << bit_size) - 1);
        (raw | mask) as i32
    } else {
        raw as i32
    }
}

/// Decodes a HID SI linear (`0x11`, centimeters) or English linear (`0x13`, inches)
/// physical extent and signed 4-bit `UnitExp` nibble into millimeters.
pub fn decode_hid_unit_to_mm(
    physical_min: i32,
    physical_max: i32,
    units: u32,
    units_exp: u32,
) -> Option<f32> {
    if physical_max <= physical_min {
        return None;
    }

    // Signed 4-bit two's-complement exponent (-8..=7)
    let mut exp = (units_exp & 0x0F) as i32;
    if exp >= 8 {
        exp -= 16;
    }

    let base_mm = match units & 0xFF {
        0x11 => 10.0_f64, // SI Linear (cm -> mm)
        0x13 => 25.4_f64, // English Linear (in -> mm)
        _ => return None,
    };

    let scale = base_mm * 10.0_f64.powi(exp);
    let span_mm = (physical_max as f64 - physical_min as f64) * scale;

    if span_mm.is_finite() && (1.0..=1000.0).contains(&span_mm) {
        Some(span_mm as f32)
    } else {
        None
    }
}

/// Resolves pad physical dimensions in mm, defaulting to `160.0 x 100.0 mm` (`is_estimated = true`)
/// whenever either axis omits valid physical bounds or linear units.
pub fn resolve_pad_dimensions(x: Option<&AxisCaps>, y: Option<&AxisCaps>) -> PadDimensionsMm {
    match (x.and_then(|c| c.physical_span_mm()), y.and_then(|c| c.physical_span_mm())) {
        (Some(w), Some(h)) => PadDimensionsMm {
            width_mm: w,
            height_mm: h,
            is_estimated: false,
        },
        _ => PadDimensionsMm::default(),
    }
}

/// Exponential moving average frame-rate estimator (ignores idle gaps > 250 ms).
#[derive(Debug, Clone)]
pub struct HzTracker {
    last_timestamp_us: Option<u64>,
    ema_hz: f32,
    alpha: f32,
}

impl Default for HzTracker {
    fn default() -> Self {
        Self::new(0.15)
    }
}

impl HzTracker {
    pub fn new(alpha: f32) -> Self {
        Self {
            last_timestamp_us: None,
            ema_hz: 0.0,
            alpha: alpha.clamp(0.01, 1.0),
        }
    }

    /// Updates and returns the smoothed Hz using a monotonic microsecond timestamp.
    pub fn record(&mut self, timestamp_us: u64) -> f32 {
        if let Some(prev) = self.last_timestamp_us {
            let dt_us = timestamp_us.saturating_sub(prev);
            // Ignore duplicate timestamps or pauses > 250ms so idle resumes stay crisp.
            if dt_us > 500 && dt_us <= 250_000 {
                let instant_hz = 1_000_000.0_f32 / (dt_us as f32);
                let clamped = instant_hz.clamp(1.0, 1000.0);
                if self.ema_hz <= 0.0 {
                    self.ema_hz = clamped;
                } else {
                    self.ema_hz = self.alpha * clamped + (1.0 - self.alpha) * self.ema_hz;
                }
            }
        }
        self.last_timestamp_us = Some(timestamp_us);
        self.ema_hz
    }

    pub fn current_hz(&self) -> f32 {
        self.ema_hz
    }
}

/// Assembles Windows Precision Touchpad single- and multi-packet HID reports into
/// complete [`TouchFrame`] snapshots without per-packet vector churn.
#[derive(Debug, Default)]
pub struct FrameAssembler {
    expected_contacts: usize,
    seen_in_frame: usize,
    in_continuation: bool,
    current_scan_time: u32,
    current_timestamp_ms: u64,
    current_timestamp_us: u64,
    pending_contacts: Vec<TouchContact>,
    hz_tracker: HzTracker,
}

impl FrameAssembler {
    pub fn new() -> Self {
        Self {
            pending_contacts: Vec::with_capacity(16),
            ..Self::default()
        }
    }

    /// Ingests one parsed HID report and invokes `on_frame` for each completed frame.
    ///
    /// Rules for Windows Precision Touchpad hybrid reporting:
    /// - When `report_contact_count > 0`, a new logical frame begins (if an older
    ///   incomplete frame was still open, it is flushed first so touches are never lost).
    /// - When `report_contact_count == 0` during an active continuation, contacts append
    ///   until `seen_in_frame >= expected_contacts`.
    /// - Only active contacts (`tip_down == true`) populate `frame.contacts`, guaranteeing
    ///   finger lifts clear immediately when the driver reports `tip_down = false`.
    pub fn push_report<F>(
        &mut self,
        report_contact_count: u32,
        scan_time: u32,
        timestamp_ms: u64,
        timestamp_us: u64,
        slots: &[TouchContact],
        mut on_frame: F,
    ) where
        F: FnMut(TouchFrame),
    {
        if report_contact_count > 0 {
            if self.in_continuation && self.seen_in_frame > 0 {
                self.flush_frame(&mut on_frame);
            }
            self.expected_contacts = report_contact_count as usize;
            self.seen_in_frame = 0;
            self.in_continuation = true;
            self.current_scan_time = scan_time;
            self.current_timestamp_ms = timestamp_ms;
            self.current_timestamp_us = timestamp_us;
            self.pending_contacts.clear();
        } else if !self.in_continuation {
            // Either a zero-contact idle report or a non-compliant driver reporting count = 0.
            let hz = self.hz_tracker.record(timestamp_us);
            let mut active = Vec::with_capacity(slots.len());
            for c in slots {
                if c.tip_down {
                    active.push(c.clone());
                }
            }
            on_frame(TouchFrame {
                timestamp_ms,
                scan_time,
                contacts: active,
                hz,
            });
            return;
        }

        // Append slots up to expected count (prevent unbounded growth if driver over-reports).
        let remaining = self.expected_contacts.saturating_sub(self.seen_in_frame);
        let take = slots.len().min(remaining);
        for c in &slots[..take] {
            self.seen_in_frame += 1;
            if c.tip_down {
                self.pending_contacts.push(c.clone());
            }
        }

        if slots.is_empty() && self.in_continuation {
            // Continuation report contained zero parseable slots; flush to avoid wedging.
            self.flush_frame(&mut on_frame);
            return;
        }

        if self.seen_in_frame >= self.expected_contacts {
            self.flush_frame(&mut on_frame);
        }
    }

    fn flush_frame<F>(&mut self, on_frame: &mut F)
    where
        F: FnMut(TouchFrame),
    {
        let hz = self.hz_tracker.record(self.current_timestamp_us);
        let contacts = std::mem::take(&mut self.pending_contacts);
        self.pending_contacts.reserve(16);
        let frame = TouchFrame {
            timestamp_ms: self.current_timestamp_ms,
            scan_time: self.current_scan_time,
            contacts,
            hz,
        };
        self.expected_contacts = 0;
        self.seen_in_frame = 0;
        self.in_continuation = false;
        on_frame(frame);
    }
}

/// Builds a classified [`TouchContact`] from normalized/millimeter values.
#[allow(clippy::too_many_arguments)]
pub fn build_contact(
    id: u32,
    x_norm: f32,
    y_norm: f32,
    width_mm: f32,
    height_mm: f32,
    confidence: bool,
    tip_down: bool,
    dims: PadDimensionsMm,
    zone_cfg: &ZoneConfig,
) -> TouchContact {
    let xn = x_norm.clamp(0.0, 1.0);
    let yn = y_norm.clamp(0.0, 1.0);
    let x_mm = xn * dims.width_mm;
    let y_mm = yn * dims.height_mm;
    let zone = classify_mm(x_mm, y_mm, dims, zone_cfg);

    TouchContact {
        id,
        x_norm: xn,
        y_norm: yn,
        x_mm,
        y_mm,
        width_mm: width_mm.max(0.0),
        height_mm: height_mm.max(0.0),
        confidence,
        tip_down,
        zone,
    }
}

// ---------------------------------------------------------------------------
// Windows-only Win32 Raw Input / PreparsedData descriptor cache & parser
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
pub mod win32 {
    use std::ffi::c_void;

    use glide_engine::{PadDimensionsMm, TouchContact, ZoneConfig};
    use windows::Win32::Devices::HumanInterfaceDevice::{
        HidP_GetButtonCaps, HidP_GetCaps, HidP_GetUsageValue, HidP_GetUsages, HidP_GetValueCaps,
        HidP_Input, HIDP_BUTTON_CAPS, HIDP_CAPS, HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS,
        PHIDP_PREPARSED_DATA,
    };
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::UI::Input::{
        GetRawInputDeviceInfoW, RIDI_DEVICENAME, RIDI_PREPARSEDDATA,
    };

    use super::{
        build_contact, resolve_pad_dimensions, sign_extend, AxisCaps, USAGE_CONFIDENCE,
        USAGE_CONTACT_COUNT, USAGE_CONTACT_ID, USAGE_HEIGHT, USAGE_PAGE_DIGITIZER,
        USAGE_PAGE_GENERIC_DESKTOP, USAGE_SCAN_TIME, USAGE_TIP_SWITCH, USAGE_WIDTH, USAGE_X,
        USAGE_Y,
    };

    #[derive(Debug, Clone)]
    struct ContactCollectionSpec {
        link_collection: u16,
        id_cap: AxisCaps,
        x_cap: AxisCaps,
        y_cap: AxisCaps,
        width_cap: Option<AxisCaps>,
        height_cap: Option<AxisCaps>,
        has_tip_switch: bool,
        has_confidence: bool,
    }

    /// Cached parsed descriptor for one Precision Touchpad `HANDLE`.
    pub struct CachedPtpDevice {
        pub device_name: String,
        pub dimensions_mm: PadDimensionsMm,
        pub max_contacts: u8,
        preparsed_buf: Vec<u8>,
        contact_count_cap: Option<AxisCaps>,
        scan_time_cap: Option<AxisCaps>,
        collections: Vec<ContactCollectionSpec>,
        usage_scratch: Vec<u16>,
    }

    fn axis_from_cap(cap: &HIDP_VALUE_CAPS) -> AxisCaps {
        AxisCaps {
            link_collection: cap.LinkCollection,
            bit_size: cap.BitSize,
            logical_min: cap.LogicalMin,
            logical_max: cap.LogicalMax,
            physical_min: cap.PhysicalMin,
            physical_max: cap.PhysicalMax,
            units: cap.Units,
            units_exp: cap.UnitsExp,
        }
    }

    fn value_cap_has_usage(cap: &HIDP_VALUE_CAPS, usage: u16) -> bool {
        unsafe {
            if cap.IsRange {
                usage >= cap.Anonymous.Range.UsageMin && usage <= cap.Anonymous.Range.UsageMax
            } else {
                cap.Anonymous.NotRange.Usage == usage
            }
        }
    }

    fn button_cap_has_usage(cap: &HIDP_BUTTON_CAPS, usage: u16) -> bool {
        unsafe {
            if cap.IsRange {
                usage >= cap.Anonymous.Range.UsageMin && usage <= cap.Anonymous.Range.UsageMax
            } else {
                cap.Anonymous.NotRange.Usage == usage
            }
        }
    }

    fn query_device_name(h_device: HANDLE) -> String {
        let mut char_count: u32 = 0;
        let _ = unsafe {
            GetRawInputDeviceInfoW(Some(h_device), RIDI_DEVICENAME, None, &mut char_count)
        };
        if char_count == 0 || char_count == u32::MAX {
            return "Unknown Precision Touchpad".into();
        }
        let mut buf = vec![0u16; char_count as usize];
        let written = unsafe {
            GetRawInputDeviceInfoW(
                Some(h_device),
                RIDI_DEVICENAME,
                Some(buf.as_mut_ptr() as *mut c_void),
                &mut char_count,
            )
        };
        if written == 0 || written == u32::MAX {
            return "Unknown Precision Touchpad".into();
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    impl CachedPtpDevice {
        /// Queries `RIDI_PREPARSEDDATA` and `RIDI_DEVICENAME` once per device handle and
        /// builds the cached contact `LinkCollection` descriptor map.
        pub fn from_handle(h_device: HANDLE) -> Option<Self> {
            let mut pp_size: u32 = 0;
            let _ = unsafe {
                GetRawInputDeviceInfoW(Some(h_device), RIDI_PREPARSEDDATA, None, &mut pp_size)
            };
            if pp_size == 0 || pp_size == u32::MAX {
                return None;
            }

            let mut preparsed_buf = vec![0u8; pp_size as usize];
            let got = unsafe {
                GetRawInputDeviceInfoW(
                    Some(h_device),
                    RIDI_PREPARSEDDATA,
                    Some(preparsed_buf.as_mut_ptr() as *mut c_void),
                    &mut pp_size,
                )
            };
            if got == u32::MAX || got == 0 {
                return None;
            }

            let ppd = PHIDP_PREPARSED_DATA(preparsed_buf.as_mut_ptr() as isize);
            let mut caps = HIDP_CAPS::default();
            if unsafe { HidP_GetCaps(ppd, &mut caps) } != HIDP_STATUS_SUCCESS {
                return None;
            }

            let mut value_caps = vec![HIDP_VALUE_CAPS::default(); caps.NumberInputValueCaps as usize];
            let mut val_len = caps.NumberInputValueCaps;
            if val_len > 0
                && unsafe { HidP_GetValueCaps(HidP_Input, value_caps.as_mut_ptr(), &mut val_len, ppd) }
                    != HIDP_STATUS_SUCCESS
            {
                return None;
            }
            value_caps.truncate(val_len as usize);

            let mut button_caps =
                vec![HIDP_BUTTON_CAPS::default(); caps.NumberInputButtonCaps as usize];
            let mut btn_len = caps.NumberInputButtonCaps;
            if btn_len > 0
                && unsafe {
                    HidP_GetButtonCaps(HidP_Input, button_caps.as_mut_ptr(), &mut btn_len, ppd)
                } != HIDP_STATUS_SUCCESS
            {
                button_caps.clear();
            } else {
                button_caps.truncate(btn_len as usize);
            }

            let mut contact_count_cap = None;
            let mut scan_time_cap = None;
            let mut link_ids: Vec<u16> = Vec::new();

            for vc in &value_caps {
                if vc.UsagePage == USAGE_PAGE_DIGITIZER {
                    if vc.LinkCollection == 0 && value_cap_has_usage(vc, USAGE_CONTACT_COUNT) {
                        contact_count_cap = Some(axis_from_cap(vc));
                    } else if vc.LinkCollection == 0 && value_cap_has_usage(vc, USAGE_SCAN_TIME) {
                        scan_time_cap = Some(axis_from_cap(vc));
                    } else if vc.LinkCollection > 0
                        && value_cap_has_usage(vc, USAGE_CONTACT_ID)
                        && !link_ids.contains(&vc.LinkCollection)
                    {
                        link_ids.push(vc.LinkCollection);
                    }
                }
            }
            link_ids.sort_unstable();

            let mut collections = Vec::new();
            for lc in link_ids {
                let mut id_cap = None;
                let mut x_cap = None;
                let mut y_cap = None;
                let mut width_cap = None;
                let mut height_cap = None;

                for vc in value_caps.iter().filter(|c| c.LinkCollection == lc) {
                    if vc.UsagePage == USAGE_PAGE_DIGITIZER {
                        if value_cap_has_usage(vc, USAGE_CONTACT_ID) {
                            id_cap = Some(axis_from_cap(vc));
                        } else if value_cap_has_usage(vc, USAGE_WIDTH) {
                            width_cap = Some(axis_from_cap(vc));
                        } else if value_cap_has_usage(vc, USAGE_HEIGHT) {
                            height_cap = Some(axis_from_cap(vc));
                        }
                    } else if vc.UsagePage == USAGE_PAGE_GENERIC_DESKTOP {
                        if value_cap_has_usage(vc, USAGE_X) {
                            x_cap = Some(axis_from_cap(vc));
                        } else if value_cap_has_usage(vc, USAGE_Y) {
                            y_cap = Some(axis_from_cap(vc));
                        }
                    }
                }

                let mut has_tip_switch = false;
                let mut has_confidence = false;
                for bc in button_caps.iter().filter(|c| c.LinkCollection == lc) {
                    if bc.UsagePage == USAGE_PAGE_DIGITIZER {
                        if button_cap_has_usage(bc, USAGE_TIP_SWITCH) {
                            has_tip_switch = true;
                        }
                        if button_cap_has_usage(bc, USAGE_CONFIDENCE) {
                            has_confidence = true;
                        }
                    }
                }

                if let (Some(id_cap), Some(x_cap), Some(y_cap)) = (id_cap, x_cap, y_cap) {
                    collections.push(ContactCollectionSpec {
                        link_collection: lc,
                        id_cap,
                        x_cap,
                        y_cap,
                        width_cap,
                        height_cap,
                        has_tip_switch,
                        has_confidence,
                    });
                }
            }

            if collections.is_empty() {
                return None;
            }

            let dimensions_mm =
                resolve_pad_dimensions(Some(&collections[0].x_cap), Some(&collections[0].y_cap));
            let max_contacts = collections.len().min(u8::MAX as usize) as u8;
            let device_name = query_device_name(h_device);

            Some(Self {
                device_name,
                dimensions_mm,
                max_contacts,
                preparsed_buf,
                contact_count_cap,
                scan_time_cap,
                collections,
                usage_scratch: Vec::with_capacity(16),
            })
        }

        /// Parses a single HID report slice into `(contact_count, scan_time)` and populates `out_slots`.
        pub fn parse_report(
            &mut self,
            report: &mut [u8],
            zone_cfg: &ZoneConfig,
            out_slots: &mut Vec<TouchContact>,
        ) -> (u32, u32) {
            out_slots.clear();
            let ppd = PHIDP_PREPARSED_DATA(self.preparsed_buf.as_mut_ptr() as isize);

            let read_value = |page: u16, lc: u16, usage: u16, cap: &AxisCaps, buf: &[u8]| -> Option<i32> {
                let mut raw: u32 = 0;
                let status = unsafe {
                    HidP_GetUsageValue(HidP_Input, page, Some(lc), usage, &mut raw, ppd, buf)
                };
                if status == HIDP_STATUS_SUCCESS {
                    Some(sign_extend(raw, cap.bit_size, cap.logical_min < 0))
                } else {
                    None
                }
            };

            let contact_count = self
                .contact_count_cap
                .as_ref()
                .and_then(|c| read_value(USAGE_PAGE_DIGITIZER, 0, USAGE_CONTACT_COUNT, c, report))
                .map(|v| v.max(0) as u32)
                .unwrap_or(0);

            let scan_time = self
                .scan_time_cap
                .as_ref()
                .and_then(|c| read_value(USAGE_PAGE_DIGITIZER, 0, USAGE_SCAN_TIME, c, report))
                .map(|v| v.max(0) as u32)
                .unwrap_or(0);

            for spec in &self.collections {
                let Some(id_raw) = read_value(
                    USAGE_PAGE_DIGITIZER,
                    spec.link_collection,
                    USAGE_CONTACT_ID,
                    &spec.id_cap,
                    report,
                ) else {
                    continue;
                };
                let Some(x_raw) = read_value(
                    USAGE_PAGE_GENERIC_DESKTOP,
                    spec.link_collection,
                    USAGE_X,
                    &spec.x_cap,
                    report,
                ) else {
                    continue;
                };
                let Some(y_raw) = read_value(
                    USAGE_PAGE_GENERIC_DESKTOP,
                    spec.link_collection,
                    USAGE_Y,
                    &spec.y_cap,
                    report,
                ) else {
                    continue;
                };

                let width_mm = spec
                    .width_cap
                    .as_ref()
                    .and_then(|c| {
                        read_value(
                            USAGE_PAGE_DIGITIZER,
                            spec.link_collection,
                            USAGE_WIDTH,
                            c,
                            report,
                        )
                            .map(|v| (v.max(0) as f32) * c.mm_per_logical(self.dimensions_mm.width_mm))
                    })
                    .unwrap_or(0.0);

                let height_mm = spec
                    .height_cap
                    .as_ref()
                    .and_then(|c| {
                        read_value(
                            USAGE_PAGE_DIGITIZER,
                            spec.link_collection,
                            USAGE_HEIGHT,
                            c,
                            report,
                        )
                            .map(|v| {
                                (v.max(0) as f32) * c.mm_per_logical(self.dimensions_mm.height_mm)
                            })
                    })
                    .unwrap_or(0.0);

                self.usage_scratch.clear();
                self.usage_scratch.resize(16, 0);
                let mut usage_len = self.usage_scratch.len() as u32;
                let btn_ok = unsafe {
                    HidP_GetUsages(
                        HidP_Input,
                        USAGE_PAGE_DIGITIZER,
                        Some(spec.link_collection),
                        self.usage_scratch.as_mut_ptr(),
                        &mut usage_len,
                        ppd,
                        report,
                    )
                } == HIDP_STATUS_SUCCESS;

                let active_usages = if btn_ok {
                    &self.usage_scratch[..usage_len as usize]
                } else {
                    &[]
                };

                let tip_down = if spec.has_tip_switch {
                    active_usages.contains(&USAGE_TIP_SWITCH)
                } else {
                    true
                };
                let confidence = if spec.has_confidence {
                    active_usages.contains(&USAGE_CONFIDENCE)
                } else {
                    true
                };

                let x_norm = spec.x_cap.normalize(x_raw);
                let y_norm = spec.y_cap.normalize(y_raw);

                out_slots.push(build_contact(
                    id_raw.max(0) as u32,
                    x_norm,
                    y_norm,
                    width_mm,
                    height_mm,
                    confidence,
                    tip_down,
                    self.dimensions_mm,
                    zone_cfg,
                ));
            }

            (contact_count, scan_time)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_si_cm_and_english_inch_to_mm() {
        // 1600 counts in SI cm (0x11) with UnitExp = -2 (0x0E) => 1600 * 10 * 10^-2 = 160.0 mm
        let w = decode_hid_unit_to_mm(0, 1600, 0x11, 0x0E).unwrap();
        assert!((w - 160.0).abs() < 1e-3);

        // 10000 counts in SI cm (0x11) with UnitExp = -3 (0x0D) => 10000 * 10 * 10^-3 = 100.0 mm
        let h = decode_hid_unit_to_mm(0, 10000, 0x11, 0x0D).unwrap();
        assert!((h - 100.0).abs() < 1e-3);

        // 4000 counts in inches (0x13) with UnitExp = -3 (0x0D) => 4.0 in = 101.6 mm
        let inch_mm = decode_hid_unit_to_mm(0, 4000, 0x13, 0x0D).unwrap();
        assert!((inch_mm - 101.6).abs() < 1e-2);

        // Invalid / missing units fall back to None
        assert!(decode_hid_unit_to_mm(0, 0, 0x11, 0x0E).is_none());
        assert!(decode_hid_unit_to_mm(0, 1000, 0x00, 0x00).is_none());
    }

    #[test]
    fn resolves_default_pad_dimensions_when_missing() {
        let dims = resolve_pad_dimensions(None, None);
        assert_eq!(dims, PadDimensionsMm::default());
        assert!(dims.is_estimated);
    }

    #[test]
    fn sign_extends_negative_hid_values() {
        assert_eq!(sign_extend(0xFFFF, 16, true), -1);
        assert_eq!(sign_extend(0x8000, 16, true), -32768);
        assert_eq!(sign_extend(0x002A, 16, true), 42);
        assert_eq!(sign_extend(0xFFFF, 16, false), 65535);
    }

    #[test]
    fn assembles_multi_packet_frames_and_clears_lifts() {
        let dims = PadDimensionsMm::default();
        let cfg = ZoneConfig::default();
        let mut assembler = FrameAssembler::new();

        let mk = |id: u32, tip_down: bool| {
            build_contact(id, 0.5, 0.5, 6.0, 6.0, true, tip_down, dims, &cfg)
        };

        let mut emitted = Vec::new();
        // Packet 1 announces 3 contacts, delivers 2
        assembler.push_report(
            3,
            100,
            10,
            10_000,
            &[mk(1, true), mk(2, true)],
            |f| emitted.push(f),
        );
        assert!(emitted.is_empty(), "frame should wait for continuation packet");

        // Packet 2 (continuation, contact_count = 0) delivers 3rd contact (lifted)
        assembler.push_report(0, 100, 10, 10_000, &[mk(3, false)], |f| emitted.push(f));
        assert_eq!(emitted.len(), 1);
        assert_eq!(emitted[0].contacts.len(), 2);
        assert_eq!(emitted[0].contacts[0].id, 1);
        assert_eq!(emitted[0].contacts[1].id, 2);

        // Next frame reports final lift cleanly -> empty contacts vector
        assembler.push_report(1, 108, 18, 18_000, &[mk(1, false)], |f| emitted.push(f));
        assert_eq!(emitted.len(), 2);
        assert!(emitted[1].contacts.is_empty());
        assert!(emitted[1].hz > 100.0 && emitted[1].hz < 150.0);
    }

    #[test]
    fn hz_tracker_smooths_125hz_and_ignores_idle_gaps() {
        let mut tracker = HzTracker::new(0.2);
        let mut t = 0u64;
        for _ in 0..20 {
            tracker.record(t);
            t += 8_000; // 125 Hz
        }
        assert!((tracker.current_hz() - 125.0).abs() < 1.0);

        // Long idle pause should not collapse Hz toward 0
        t += 5_000_000;
        let after_pause = tracker.record(t);
        assert!((after_pause - 125.0).abs() < 1.0);
    }
}
