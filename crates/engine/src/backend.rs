use crossbeam_channel::{bounded, Receiver, Sender, TrySendError};

use crate::exclusions::ForegroundAppInfo;
use crate::glider::AppEntry;
use crate::rails::RailKind;
use crate::types::{DeviceInfo, PermissionStatus, TouchFrame, ZoneConfig};

/// Default capacity of the bounded non-blocking telemetry channel.
pub const FRAME_CHANNEL_CAPACITY: usize = 4;

/// Lock-free bounded frame sink using drop-oldest backpressure so high-frequency
/// input threads (`WM_INPUT`) never block waiting on UI rendering.
#[derive(Clone)]
pub struct FrameSink {
    tx: Sender<TouchFrame>,
    rx: Receiver<TouchFrame>,
}

impl FrameSink {
    /// Sends a completed frame without blocking. When full, evicts the oldest queued
    /// frame (bounded retry loop) so the latest coordinates and finger lifts win.
    pub fn push(&self, frame: TouchFrame) {
        let mut pending = frame;
        for _ in 0..=FRAME_CHANNEL_CAPACITY {
            match self.tx.try_send(pending) {
                Ok(()) => return,
                Err(TrySendError::Full(returned)) => {
                    let _ = self.rx.try_recv();
                    pending = returned;
                }
                Err(TrySendError::Disconnected(_)) => return,
            }
        }
    }
}

/// Consumer side of the bounded telemetry channel.
pub type FrameReceiver = Receiver<TouchFrame>;

/// Creates a paired non-blocking [`FrameSink`] and [`FrameReceiver`].
pub fn create_frame_channel(capacity: usize) -> (FrameSink, FrameReceiver) {
    let cap = capacity.max(1);
    let (tx, rx) = bounded(cap);
    let sink = FrameSink {
        tx,
        rx: rx.clone(),
    };
    (sink, rx)
}

/// Platform-agnostic trackpad telemetry backend implemented by `platform-win` and `platform-mac`.
pub trait TrackpadBackend: Send {
    /// Starts ingesting raw multitouch frames into `sink`.
    fn start(&mut self, sink: FrameSink) -> Result<(), String>;

    /// Stops ingesting frames and releases native OS resources.
    fn stop(&mut self);

    /// Returns the latest hardware/driver diagnostic snapshot.
    fn device_info(&self) -> DeviceInfo;

    /// Applies updated millimeter zone rules for live contact classification.
    fn update_zone_config(&self, config: ZoneConfig);

    /// Reads the currently active zone configuration.
    fn zone_config(&self) -> ZoneConfig;
}

/// Platform-agnostic OS action controller (cursor freeze, volume, brightness,
/// timeline scrub keys, haptics, and accessibility trust status).
pub trait OsController: Send + Sync {
    /// Atomically enables/disables pointer motion suppression with zero blocking.
    fn set_cursor_frozen(&self, frozen: bool);

    /// Returns whether OS cursor motion is currently frozen.
    fn is_cursor_frozen(&self) -> bool;

    /// Reads current display brightness (`0.0..=1.0`), if supported.
    fn get_brightness(&self) -> Option<f32>;

    /// Applies a relative brightness delta (`-1.0..=1.0`) and returns the new value.
    fn adjust_brightness_delta(&self, delta: f32) -> Option<f32>;

    /// Reads current system output volume (`0.0..=1.0`), if supported.
    fn get_volume(&self) -> Option<f32>;

    /// Applies a relative output volume delta (`-1.0..=1.0`) and returns the new value.
    fn adjust_volume_delta(&self, delta: f32) -> Option<f32>;

    /// Posts a timeline scrub key event (`+1` right arrow, `-1` left arrow).
    fn timeline_seek_step(&self, direction: i8);

    /// Triggers a native tactile detent pulse for the active rail.
    fn haptic_detent(&self, rail: RailKind);

    /// Triggers a lighter tactile tap when an anchor warp commits.
    fn haptic_anchor_pulse(&self);

    /// Triggers a crisp level-change confirmation pulse when committing an app switch.
    fn haptic_confirm_pulse(&self);

    /// Lists regular running GUI applications with optional cached 64x64 PNG icons.
    fn list_running_apps(&self) -> Vec<AppEntry>;

    /// Pre-warms the running app icon cache off the main/touch threads.
    fn prewarm_app_icons(&self);

    /// Immediately brings the running app with `pid` to the foreground (unhiding if needed).
    fn activate_app(&self, pid: u32) -> Result<(), String>;

    /// Returns the currently focused foreground app (bundle ID / exe name + fullscreen flag).
    fn foreground_app(&self) -> Option<ForegroundAppInfo>;

    /// Teleports the OS cursor to normalized `(target_x_norm, target_y_norm)` inside the
    /// active display bounds inset by `edge_inset_px`, cancelling post-warp suppression.
    fn warp_cursor(
        &self,
        target_x_norm: f32,
        target_y_norm: f32,
        edge_inset_px: f32,
        save_undo_snapshot: bool,
    );

    /// Restores the cursor back to the position saved before the last anchor warp.
    fn undo_last_warp(&self);

    /// Returns `true` when any primary/secondary mouse button is currently held down.
    fn is_any_mouse_button_down(&self) -> bool;

    /// Returns whether OS accessibility/input injection permission is granted.
    fn check_accessibility_permission(&self) -> bool;

    /// Prompts the OS accessibility trust dialog (when supported).
    fn request_accessibility_permission(&self);

    /// Structured permission status for the UI.
    fn permission_status(&self) -> PermissionStatus;

    /// Stops any background event-tap or hook threads cleanly.
    fn shutdown(&self);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_frame(scan_time: u32) -> TouchFrame {
        TouchFrame {
            timestamp_ms: scan_time as u64,
            scan_time,
            contacts: Vec::new(),
            hz: 0.0,
        }
    }

    #[test]
    fn frame_sink_drops_oldest_when_full() {
        let (sink, rx) = create_frame_channel(FRAME_CHANNEL_CAPACITY);
        for i in 1..=6 {
            sink.push(empty_frame(i));
        }

        let mut received = Vec::new();
        while let Ok(frame) = rx.try_recv() {
            received.push(frame.scan_time);
        }
        assert_eq!(received, vec![3, 4, 5, 6]);
    }
}
