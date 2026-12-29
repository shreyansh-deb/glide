use serde::{Deserialize, Serialize};

/// Default trackpad width (mm) when a HID driver omits physical extents.
pub const DEFAULT_PAD_WIDTH_MM: f32 = 160.0;
/// Default trackpad height (mm) when a HID driver omits physical extents.
pub const DEFAULT_PAD_HEIGHT_MM: f32 = 100.0;

/// Physical trackpad surface dimensions in millimeters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PadDimensionsMm {
    pub width_mm: f32,
    pub height_mm: f32,
    pub is_estimated: bool,
}

impl Default for PadDimensionsMm {
    fn default() -> Self {
        Self {
            width_mm: DEFAULT_PAD_WIDTH_MM,
            height_mm: DEFAULT_PAD_HEIGHT_MM,
            is_estimated: true,
        }
    }
}

/// Spatial interaction zone classification on the trackpad surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ZoneId {
    LeftRail,
    RightRail,
    TopRail,
    BottomSafe,
    BottomGlider,
    AnchorTopLeft,
    AnchorTopRight,
    AnchorBottomLeft,
    AnchorBottomRight,
    NeutralCenter,
}

impl ZoneId {
    pub fn label(self) -> &'static str {
        match self {
            ZoneId::LeftRail => "Brightness Rail",
            ZoneId::RightRail => "Volume Rail",
            ZoneId::TopRail => "Timeline Rail",
            ZoneId::BottomSafe => "Bottom Safe",
            ZoneId::BottomGlider => "App Glider",
            ZoneId::AnchorTopLeft => "Anchor Top-Left",
            ZoneId::AnchorTopRight => "Anchor Top-Right",
            ZoneId::AnchorBottomLeft => "Anchor Bottom-Left",
            ZoneId::AnchorBottomRight => "Anchor Bottom-Right",
            ZoneId::NeutralCenter => "Neutral Center",
        }
    }
}

/// Millimeter-based spatial zone boundaries so layout scales across trackpad sizes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ZoneConfig {
    /// Left vertical rail width (mm), mapped to Brightness.
    pub left_rail_mm: f32,
    /// Right vertical rail width (mm), mapped to Volume.
    pub right_rail_mm: f32,
    /// Top horizontal rail height (mm), mapped to Media Timeline Scrubber.
    pub top_rail_mm: f32,
    /// Bottom palm/click safe strip height (mm); centered section hosts the App Glider.
    pub bottom_safe_mm: f32,
    /// Horizontal outer corner guard (mm) along the bottom strip reserved for palms.
    pub bottom_corner_guard_mm: f32,
    /// Centered pure-relative safe zone fraction of active interior (`0.1..=0.95`).
    pub neutral_center_ratio: f32,
    /// Cooldown duration (ms) after finger lift.
    pub lift_cooldown_ms: u32,
}

impl Default for ZoneConfig {
    fn default() -> Self {
        Self {
            left_rail_mm: 11.0,
            right_rail_mm: 11.0,
            top_rail_mm: 10.0,
            bottom_safe_mm: 12.0,
            bottom_corner_guard_mm: 16.0,
            neutral_center_ratio: 0.55,
            lift_cooldown_ms: 450,
        }
    }
}

impl ZoneConfig {
    /// Validates user-supplied zone parameters against finite bounds and safe minimums.
    pub fn validate(&self, dims: PadDimensionsMm) -> Result<(), String> {
        let fields = [
            ("left_rail_mm", self.left_rail_mm),
            ("right_rail_mm", self.right_rail_mm),
            ("top_rail_mm", self.top_rail_mm),
            ("bottom_safe_mm", self.bottom_safe_mm),
            ("bottom_corner_guard_mm", self.bottom_corner_guard_mm),
            ("neutral_center_ratio", self.neutral_center_ratio),
        ];

        for (name, val) in fields {
            if !val.is_finite() {
                return Err(format!("{name} must be a finite number"));
            }
        }

        if self.left_rail_mm < 0.0 || self.right_rail_mm < 0.0 {
            return Err("side rail widths cannot be negative".into());
        }
        if self.top_rail_mm < 0.0 || self.bottom_safe_mm < 0.0 {
            return Err("top/bottom strip heights cannot be negative".into());
        }
        if self.bottom_corner_guard_mm < 0.0 {
            return Err("bottom_corner_guard_mm cannot be negative".into());
        }
        if self.bottom_corner_guard_mm * 2.0 >= dims.width_mm - 20.0 {
            return Err("bottom_corner_guard_mm leaves too little glider width".into());
        }
        if self.left_rail_mm + self.right_rail_mm >= dims.width_mm - 20.0 {
            return Err("left and right rails leave too little active width".into());
        }
        if self.top_rail_mm + self.bottom_safe_mm >= dims.height_mm - 20.0 {
            return Err("top rail and bottom safe strip leave too little active height".into());
        }
        if !(0.1..=0.95).contains(&self.neutral_center_ratio) {
            return Err("neutral_center_ratio must be between 0.1 and 0.95".into());
        }
        if self.lift_cooldown_ms > 5000 {
            return Err("lift_cooldown_ms must be <= 5000 ms".into());
        }

        Ok(())
    }
}

/// Single finger (or palm-flagged) contact sample within a multitouch frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TouchContact {
    /// HID Contact ID (`0x0D / 0x51`).
    pub id: u32,
    /// Normalized X position (`0.0..=1.0`, top-left origin).
    pub x_norm: f32,
    /// Normalized Y position (`0.0..=1.0`, top-left origin).
    pub y_norm: f32,
    /// Physical X position in millimeters from left edge.
    pub x_mm: f32,
    /// Physical Y position in millimeters from top edge.
    pub y_mm: f32,
    /// Contact ellipse width in millimeters (`0.0` if unreported).
    pub width_mm: f32,
    /// Contact ellipse height in millimeters (`0.0` if unreported).
    pub height_mm: f32,
    /// HID Confidence usage (`0x0D / 0x47`); `false` indicates palm candidate.
    pub confidence: bool,
    /// HID Tip Switch usage (`0x0D / 0x42`).
    pub tip_down: bool,
    /// Classified spatial zone for this contact's millimeter coordinate.
    pub zone: ZoneId,
}

/// Complete assembled multitouch frame emitted by a platform backend.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TouchFrame {
    pub timestamp_ms: u64,
    pub scan_time: u32,
    pub contacts: Vec<TouchContact>,
    /// Smoothed exponential moving average frame rate (Hz).
    pub hz: f32,
}

/// Hardware and backend diagnostic metadata surfaced to the UI inspector.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub connected: bool,
    pub device_name: String,
    pub dimensions_mm: PadDimensionsMm,
    pub max_contacts: u8,
    pub backend: String,
    pub diagnostic_hint: Option<String>,
}

/// OS input-control permission state surfaced to the UI banner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PermissionStatus {
    pub accessibility_granted: bool,
    pub platform: String,
}
