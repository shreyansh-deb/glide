import { SlidersVertical } from "lucide-react";
import { G2Surface } from "../ui/G2Surface";
import { IconHalo } from "../ui/IconHalo";
import { MorphVolumeIcon } from "../ui/MorphIcons";
import { OvershootToggle } from "../ui/OvershootToggle";
import { SegmentedPill } from "../ui/SegmentedPill";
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

  const volPreviewLevel = audioProfile === "OFF" ? 0 : audioProfile === "GLASS" ? 0.9 : 0.48;

  return (
    <G2Surface radius={24} smoothing={0.6} className="bento-card module-card">
      <div className="card-header">
        <div className="card-title-row">
          <IconHalo tone="teal" size={38}>
            <SlidersVertical size={16} strokeWidth={2} aria-hidden="true" />
          </IconHalo>
          <div>
            <h2 className="card-title">Edge rails</h2>
            <p className="card-subtitle">Direction-gated slide bars</p>
          </div>
        </div>
        <OvershootToggle
          label=""
          checked={railConfig.enabled}
          onChange={(enabled) => patch({ enabled })}
        />
      </div>

      <div className="toggles-stack">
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
          <MorphVolumeIcon level={volPreviewLevel} size={15} />
          <span>Audio ticks</span>
        </span>
        <SegmentedPill
          options={AUDIO_PROFILES}
          value={audioProfile}
          onChange={onAudioProfileChange}
          ariaLabel="Tactile audio tick profile"
          size="sm"
          fullWidth
        />
      </div>
    </G2Surface>
  );
}
