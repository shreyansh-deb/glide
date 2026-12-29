import { SlidersVertical, Volume2 } from "lucide-react";
import { G2Surface } from "../ui/G2Surface";
import { OvershootToggle } from "../ui/OvershootToggle";
import type { AudioProfile, RailConfig } from "../types";

interface EdgeRailsCardProps {
  railConfig: RailConfig;
  onRailConfigChange: (next: RailConfig) => void;
  hapticsEnabled: boolean;
  onHapticsChange: (next: boolean) => void;
  audioProfile: AudioProfile;
  onAudioProfileChange: (next: AudioProfile) => void;
}

const AUDIO_PROFILES: { id: AudioProfile; label: string }[] = [
  { id: "OFF", label: "Off" },
  { id: "DROPLET", label: "Droplet" },
  { id: "WOOD", label: "Wood" },
  { id: "GLASS", label: "Glass" },
];

export function EdgeRailsCard({
  railConfig,
  onRailConfigChange,
  hapticsEnabled,
  onHapticsChange,
  audioProfile,
  onAudioProfileChange,
}: EdgeRailsCardProps) {
  const patch = (partial: Partial<RailConfig>) => {
    onRailConfigChange({ ...railConfig, ...partial });
  };

  return (
    <G2Surface radius={22} smoothing={0.6} className="bento-card">
      <div className="card-header">
        <div className="card-title-row">
          <span className="icon-badge icon-teal">
            <SlidersVertical size={15} strokeWidth={2} aria-hidden="true" />
          </span>
          <div>
            <h2 className="card-title">Edge rails</h2>
            <p className="card-subtitle">Direction-gated controls</p>
          </div>
        </div>
      </div>

      <div className="toggles-stack">
        <OvershootToggle
          label="Edge rails"
          description="Master enable for slide bars and cursor freeze"
          checked={railConfig.enabled}
          onChange={(enabled) => patch({ enabled })}
        />
        <OvershootToggle
          label="Brightness (Left)"
          description="Vertical slide on left edge strip"
          checked={railConfig.brightness_enabled}
          onChange={(brightness_enabled) => patch({ brightness_enabled })}
        />
        <OvershootToggle
          label="Volume (Right)"
          description="Vertical slide on right edge strip"
          checked={railConfig.volume_enabled}
          onChange={(volume_enabled) => patch({ volume_enabled })}
        />
        <OvershootToggle
          label="Timeline (Top)"
          description="Horizontal scrub steps along top edge"
          checked={railConfig.timeline_enabled}
          onChange={(timeline_enabled) => patch({ timeline_enabled })}
        />
        <OvershootToggle
          label="Haptics"
          description="Native Taptic detent ticks every 5%"
          checked={hapticsEnabled}
          onChange={onHapticsChange}
        />
      </div>

      <div className="toggle-divider" />

      <div className="audio-profile-row">
        <span className="audio-profile-label">
          <Volume2 size={13} strokeWidth={2} aria-hidden="true" />
          Audio ticks
        </span>
        <div className="profile-segment" role="group" aria-label="Tactile audio tick profile">
          {AUDIO_PROFILES.map((p) => (
            <button
              key={p.id}
              type="button"
              className={`profile-btn ${audioProfile === p.id ? "is-selected" : ""}`}
              aria-pressed={audioProfile === p.id}
              onClick={() => onAudioProfileChange(p.id)}
            >
              {p.label}
            </button>
          ))}
        </div>
      </div>
    </G2Surface>
  );
}
