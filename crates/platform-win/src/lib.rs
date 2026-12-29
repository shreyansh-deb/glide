//! Windows 11 Precision Touchpad Raw Input HID backend.
//!
//! Uses a dedicated `glide-raw-input` OS thread with a message-only window
//! (`HWND_MESSAGE`) registered with `RIDEV_INPUTSINK` so raw multitouch HID
//! packets stream even while Glide is unfocused.

pub mod hid_parser;
pub mod os_control;

pub use os_control::WindowsOsController;

#[cfg(target_os = "windows")]
mod raw_input;

#[cfg(target_os = "windows")]
pub use raw_input::WindowsTrackpadBackend;

#[cfg(not(target_os = "windows"))]
mod stub {
    use std::sync::{Arc, RwLock};

    use glide_engine::{DeviceInfo, FrameSink, PadDimensionsMm, TrackpadBackend, ZoneConfig};

    /// Non-Windows compiling stub so `cargo check --workspace` succeeds on macOS/Linux.
    pub struct WindowsTrackpadBackend {
        zone_config: Arc<RwLock<ZoneConfig>>,
    }

    impl WindowsTrackpadBackend {
        pub fn new(initial_zone_config: ZoneConfig) -> Self {
            Self {
                zone_config: Arc::new(RwLock::new(initial_zone_config)),
            }
        }
    }

    impl Default for WindowsTrackpadBackend {
        fn default() -> Self {
            Self::new(ZoneConfig::default())
        }
    }

    impl TrackpadBackend for WindowsTrackpadBackend {
        fn start(&mut self, _sink: FrameSink) -> Result<(), String> {
            Ok(())
        }

        fn stop(&mut self) {}

        fn device_info(&self) -> DeviceInfo {
            DeviceInfo {
                connected: false,
                device_name: "Windows Precision Touchpad (Unavailable on this OS)".into(),
                dimensions_mm: PadDimensionsMm::default(),
                max_contacts: 0,
                backend: "platform-win (stub)".into(),
                diagnostic_hint: Some(
                    "Build and run on Windows 11 to ingest live Raw Input HID packets.".into(),
                ),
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

#[cfg(not(target_os = "windows"))]
pub use stub::WindowsTrackpadBackend;
