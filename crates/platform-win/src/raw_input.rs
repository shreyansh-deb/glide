//! Dedicated `glide-raw-input` Windows thread hosting a message-only window (`HWND_MESSAGE`)
//! registered for Precision Touchpad Raw Input (`0x0D / 0x05`, `RIDEV_INPUTSINK`).

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use glide_engine::{DeviceInfo, FrameSink, PadDimensionsMm, TouchContact, TrackpadBackend, ZoneConfig};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
    RIDEV_INPUTSINK, RID_INPUT, RIM_TYPEHID,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetWindowLongPtrW, PostMessageW, PostQuitMessage, RegisterClassExW, SetWindowLongPtrW,
    TranslateMessage, GWLP_USERDATA, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE,
    WM_DESTROY, WM_INPUT, WNDCLASSEXW,
};

use crate::hid_parser::win32::CachedPtpDevice;
use crate::hid_parser::{FrameAssembler, USAGE_PAGE_DIGITIZER, USAGE_TOUCH_PAD};

struct RawInputState {
    sink: FrameSink,
    zone_config: Arc<RwLock<ZoneConfig>>,
    device_info: Arc<RwLock<DeviceInfo>>,
    cache: HashMap<isize, CachedPtpDevice>,
    assembler: FrameAssembler,
    raw_buf: Vec<u8>,
    slot_scratch: Vec<TouchContact>,
    epoch: Instant,
}

impl RawInputState {
    fn handle_wm_input(&mut self, lparam: LPARAM) {
        let h_raw = HRAWINPUT(lparam.0 as *mut c_void);
        let header_size = size_of::<RAWINPUTHEADER>() as u32;
        let mut size: u32 = 0;

        let rc = unsafe { GetRawInputData(h_raw, RID_INPUT, None, &mut size, header_size) };
        if rc == u32::MAX || size < header_size {
            return;
        }

        if self.raw_buf.len() < size as usize {
            self.raw_buf.resize(size as usize, 0);
        }

        let got = unsafe {
            GetRawInputData(
                h_raw,
                RID_INPUT,
                Some(self.raw_buf.as_mut_ptr() as *mut c_void),
                &mut size,
                header_size,
            )
        };
        if got == u32::MAX || got < header_size {
            return;
        }

        let (h_device, device_key, hid_count, hid_size, data_offset) = {
            let raw = unsafe { &*(self.raw_buf.as_ptr() as *const RAWINPUT) };
            if raw.header.dwType != RIM_TYPEHID.0 {
                return;
            }
            let (count, sz) = unsafe { (raw.data.hid.dwCount, raw.data.hid.dwSizeHid) };
            let offset = unsafe {
                let base = raw as *const RAWINPUT as usize;
                let payload = std::ptr::addr_of!(raw.data.hid.bRawData) as usize;
                payload.saturating_sub(base)
            };
            (raw.header.hDevice, raw.header.hDevice.0 as isize, count, sz, offset)
        };

        if hid_count == 0 || hid_size == 0 {
            return;
        }
        let needed = data_offset + (hid_count as usize) * (hid_size as usize);
        if self.raw_buf.len() < needed {
            return;
        }

        let device = match self.cache.entry(device_key) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(slot) => {
                let Some(parsed) = CachedPtpDevice::from_handle(h_device) else {
                    return;
                };
                if let Ok(mut info) = self.device_info.write() {
                    info.connected = true;
                    info.device_name = parsed.device_name.clone();
                    info.dimensions_mm = parsed.dimensions_mm;
                    info.max_contacts = parsed.max_contacts;
                    info.diagnostic_hint = if parsed.dimensions_mm.is_estimated {
                        Some(
                            "Driver omitted physical HID extents; using estimated 160 × 100 mm geometry."
                                .into(),
                        )
                    } else {
                        None
                    };
                }
                slot.insert(parsed)
            }
        };

        let zone_cfg = self
            .zone_config
            .read()
            .map(|g| *g)
            .unwrap_or_default();

        let elapsed = self.epoch.elapsed();
        let timestamp_ms = elapsed.as_millis() as u64;
        let timestamp_us = elapsed.as_micros() as u64;

        for i in 0..hid_count as usize {
            let start = data_offset + i * hid_size as usize;
            let end = start + hid_size as usize;
            let report = &mut self.raw_buf[start..end];

            let (contact_count, scan_time) =
                device.parse_report(report, &zone_cfg, &mut self.slot_scratch);

            let sink = &self.sink;
            self.assembler.push_report(
                contact_count,
                scan_time,
                timestamp_ms,
                timestamp_us,
                &self.slot_scratch,
                |frame| sink.push(frame),
            );
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_INPUT => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut RawInputState;
            if !ptr.is_null() {
                (*ptr).handle_wm_input(lparam);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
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

/// Windows 11 Raw Input Precision Touchpad backend.
pub struct WindowsTrackpadBackend {
    zone_config: Arc<RwLock<ZoneConfig>>,
    device_info: Arc<RwLock<DeviceInfo>>,
    hwnd_raw: Arc<AtomicIsize>,
    thread_handle: Option<JoinHandle<()>>,
}

impl WindowsTrackpadBackend {
    pub fn new(initial_zone_config: ZoneConfig) -> Self {
        let device_info = DeviceInfo {
            connected: false,
            device_name: "Waiting for Precision Touchpad…".into(),
            dimensions_mm: PadDimensionsMm::default(),
            max_contacts: 0,
            backend: "platform-win (Raw Input HID)".into(),
            diagnostic_hint: Some(
                "Touch the trackpad to discover HID PreparsedData descriptors and physical dimensions."
                    .into(),
            ),
        };

        Self {
            zone_config: Arc::new(RwLock::new(initial_zone_config)),
            device_info: Arc::new(RwLock::new(device_info)),
            hwnd_raw: Arc::new(AtomicIsize::new(0)),
            thread_handle: None,
        }
    }
}

impl Default for WindowsTrackpadBackend {
    fn default() -> Self {
        Self::new(ZoneConfig::default())
    }
}

impl TrackpadBackend for WindowsTrackpadBackend {
    fn start(&mut self, sink: FrameSink) -> Result<(), String> {
        if self.thread_handle.is_some() {
            return Ok(());
        }

        let zone_config = Arc::clone(&self.zone_config);
        let device_info = Arc::clone(&self.device_info);
        let hwnd_raw = Arc::clone(&self.hwnd_raw);

        let handle = thread::Builder::new()
            .name("glide-raw-input".into())
            .spawn(move || unsafe {
                let class_name: PCWSTR = w!("GlideRawInputMessageWindow");
                let h_instance: HINSTANCE = match GetModuleHandleW(None) {
                    Ok(h) => h.into(),
                    Err(e) => {
                        if let Ok(mut info) = device_info.write() {
                            info.diagnostic_hint = Some(format!("GetModuleHandleW failed: {e}"));
                        }
                        return;
                    }
                };

                let wc = WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(wnd_proc),
                    hInstance: h_instance,
                    lpszClassName: class_name,
                    ..Default::default()
                };
                let _ = RegisterClassExW(&wc);

                let hwnd = match CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    class_name,
                    w!("GlideRawInputSink"),
                    WINDOW_STYLE(0),
                    0,
                    0,
                    0,
                    0,
                    Some(HWND_MESSAGE),
                    None,
                    Some(h_instance),
                    None,
                ) {
                    Ok(h) => h,
                    Err(e) => {
                        if let Ok(mut info) = device_info.write() {
                            info.diagnostic_hint = Some(format!("CreateWindowExW failed: {e}"));
                        }
                        return;
                    }
                };

                let mut state = Box::new(RawInputState {
                    sink,
                    zone_config,
                    device_info: Arc::clone(&device_info),
                    cache: HashMap::new(),
                    assembler: FrameAssembler::new(),
                    raw_buf: Vec::with_capacity(512),
                    slot_scratch: Vec::with_capacity(16),
                    epoch: Instant::now(),
                });

                SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&mut *state as *mut RawInputState) as isize);
                hwnd_raw.store(hwnd.0 as isize, Ordering::Release);

                let rid = [RAWINPUTDEVICE {
                    usUsagePage: USAGE_PAGE_DIGITIZER,
                    usUsage: USAGE_TOUCH_PAD,
                    dwFlags: RIDEV_INPUTSINK,
                    hwndTarget: hwnd,
                }];

                if let Err(e) = RegisterRawInputDevices(&rid, size_of::<RAWINPUTDEVICE>() as u32) {
                    if let Ok(mut info) = device_info.write() {
                        info.diagnostic_hint = Some(format!(
                            "RegisterRawInputDevices (0x0D/0x05) failed: {e}"
                        ));
                    }
                    let _ = DestroyWindow(hwnd);
                    hwnd_raw.store(0, Ordering::Release);
                    return;
                }

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                hwnd_raw.store(0, Ordering::Release);
                drop(state);
            })
            .map_err(|e| format!("failed to spawn glide-raw-input thread: {e}"))?;

        self.thread_handle = Some(handle);
        Ok(())
    }

    fn stop(&mut self) {
        let raw_hwnd = self.hwnd_raw.load(Ordering::Acquire);
        if raw_hwnd != 0 {
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(raw_hwnd as *mut c_void)),
                    WM_CLOSE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
        if let Some(handle) = self.thread_handle.take() {
            let _ = handle.join();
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
                backend: "platform-win".into(),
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

impl Drop for WindowsTrackpadBackend {
    fn drop(&mut self) {
        self.stop();
    }
}
