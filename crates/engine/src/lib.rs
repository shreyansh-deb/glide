//! OS-agnostic core types, zone geometry classification, edge rail, anchor,
//! and bottom app glider state machines, plus backend traits for Glide.

pub mod anchor;
pub mod backend;
pub mod config;
pub mod exclusions;
pub mod glider;
pub mod rails;
pub mod types;
pub mod zones;

pub use anchor::{
    is_anchor_zone, map_anchor_to_screen, AnchorCommand, AnchorConfig, AnchorEngine,
    AnchorEventPayload, AnchorMappingMode,
};
pub use backend::{create_frame_channel, FrameReceiver, FrameSink, OsController, TrackpadBackend};
pub use config::{GlideSettings, CURRENT_SCHEMA_VERSION, DEFAULT_PANIC_SHORTCUT};
pub use exclusions::{
    evaluate_exclusions, AppExclusionRule, EffectivePauseState, ExclusionConfig, ForegroundAppInfo,
};
pub use glider::{
    AppEntry, GliderCommand, GliderConfig, GliderEngine, GliderPhase, GliderTelemetry,
};
pub use rails::{
    EngineCommand, HudState, RailConfig, RailEngine, RailKind, RailPhase, RailTelemetry,
};
pub use types::{
    DeviceInfo, PadDimensionsMm, PermissionStatus, TouchContact, TouchFrame, ZoneConfig, ZoneId,
};
pub use zones::{classify_contact, classify_mm, compute_zone_geometry, ZoneGeometry};
