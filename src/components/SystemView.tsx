import { useState } from "react";
import {
  Check,
  Copy,
  Download,
  Gamepad2,
  Keyboard,
  Palette,
  Plus,
  RotateCcw,
  ShieldCheck,
  ShieldOff,
  Trash2,
  Upload,
} from "lucide-react";
import { G2Surface } from "../ui/G2Surface";
import { IconHalo, ScallopedSwatch } from "../ui/IconHalo";
import { OvershootToggle } from "../ui/OvershootToggle";
import {
  ACCENT_PALETTES,
  PRESET_GAMING_RULES,
  type AccentPaletteId,
  type ActiveRuntimeStatus,
  type AppEntry,
  type AppExclusionRule,
  type ExclusionConfig,
  type PermissionStatus,
} from "../types";

interface SystemViewProps {
  exclusionConfig: ExclusionConfig;
  runtimeStatus: ActiveRuntimeStatus;
  runningApps: AppEntry[];
  permissionStatus: PermissionStatus;
  minimizeToTray: boolean;
  launchAtLogin: boolean;
  panicShortcut: string;
  accentPalette: AccentPaletteId;
  isLightTheme: boolean;
  onAccentPaletteChange: (next: AccentPaletteId) => void;
  onExclusionConfigChange: (next: ExclusionConfig) => void;
  onMinimizeToTrayChange: (next: boolean) => void;
  onLaunchAtLoginChange: (next: boolean) => void;
  onRequestAccessibility: () => void;
  onExportJson: () => Promise<string>;
  onImportJson: (json: string) => Promise<void>;
  onResetDefaults: () => Promise<void>;
  onToast: (message: string, tone?: "ok" | "info" | "warn") => void;
}

function cleanAppIdentifier(entry: AppEntry, fg: ActiveRuntimeStatus["foreground_app"]): string {
  if (fg && fg.pid === entry.pid && fg.identifier) {
    return fg.identifier;
  }
  const hashIdx = entry.id.indexOf("#");
  if (hashIdx > 0) {
    return entry.id.slice(0, hashIdx);
  }
  if (entry.id.startsWith("hwnd:")) {
    return entry.name;
  }
  return entry.id;
}

function formatShortcutLabel(shortcut: string, platform: string): string {
  const isMac =
    platform.toLowerCase().includes("mac") ||
    (typeof navigator !== "undefined" && navigator.platform.toLowerCase().includes("mac"));
  const tokens = shortcut.split("+").map((t) => t.trim());
  return tokens
    .map((tok) => {
      const lower = tok.toLowerCase();
      if (lower === "commandorcontrol" || lower === "cmdorctrl") return isMac ? "Cmd" : "Ctrl";
      if (lower === "alt" || lower === "option") return isMac ? "Opt" : "Alt";
      return tok;
    })
    .join(" + ");
}

export function SystemView({
  exclusionConfig,
  runtimeStatus,
  runningApps,
  permissionStatus,
  minimizeToTray,
  launchAtLogin,
  panicShortcut,
  accentPalette,
  isLightTheme,
  onAccentPaletteChange,
  onExclusionConfigChange,
  onMinimizeToTrayChange,
  onLaunchAtLoginChange,
  onRequestAccessibility,
  onExportJson,
  onImportJson,
  onResetDefaults,
  onToast,
}: SystemViewProps) {
  const [customId, setCustomId] = useState("");
  const [customName, setCustomName] = useState("");
  const [importOpen, setImportOpen] = useState(false);
  const [importText, setImportText] = useState("");
  const [copiedBackup, setCopiedBackup] = useState(false);
  const [confirmReset, setConfirmReset] = useState(false);

  const existingIds = new Set(exclusionConfig.rules.map((r) => r.identifier.toLowerCase()));
  const fg = runtimeStatus.foreground_app;

  const addRule = (appName: string, identifier: string) => {
    const cleanId = identifier.trim();
    const cleanName = appName.trim() || cleanId;
    if (!cleanId) return;
    const key = cleanId.toLowerCase();
    if (existingIds.has(key)) return;

    const rule: AppExclusionRule = {
      id: key,
      app_name: cleanName,
      identifier: cleanId,
      pause_rails: true,
      pause_anchor: true,
      pause_glider: true,
    };
    onExclusionConfigChange({
      ...exclusionConfig,
      rules: [...exclusionConfig.rules, rule],
    });
    onToast(`Added exclusion for ${cleanName}`, "ok");
  };

  const addPresets = () => {
    const merged = [...exclusionConfig.rules];
    let added = 0;
    for (const preset of PRESET_GAMING_RULES) {
      if (!existingIds.has(preset.identifier.toLowerCase())) {
        merged.push(preset);
        added++;
      }
    }
    if (added === 0) {
      onToast("Gaming presets are already added", "info");
      return;
    }
    onExclusionConfigChange({ ...exclusionConfig, rules: merged });
    onToast(`Added ${added} gaming preset ${added === 1 ? "rule" : "rules"}`, "ok");
  };

  const toggleRuleField = (
    id: string,
    field: "pause_rails" | "pause_anchor" | "pause_glider"
  ) => {
    onExclusionConfigChange({
      ...exclusionConfig,
      rules: exclusionConfig.rules.map((r) =>
        r.id === id ? { ...r, [field]: !r[field] } : r
      ),
    });
  };

  const removeRule = (id: string, name: string) => {
    onExclusionConfigChange({
      ...exclusionConfig,
      rules: exclusionConfig.rules.filter((r) => r.id !== id),
    });
    onToast(`Removed rule for ${name}`, "info");
  };

  const handleManualAdd = (e: React.FormEvent) => {
    e.preventDefault();
    if (!customId.trim()) return;
    addRule(customName, customId);
    setCustomId("");
    setCustomName("");
  };

  const handleCopyBackup = async () => {
    try {
      const json = await onExportJson();
      await navigator.clipboard.writeText(json);
      setCopiedBackup(true);
      onToast("JSON backup copied to clipboard", "ok");
      window.setTimeout(() => setCopiedBackup(false), 1800);
    } catch {
      onToast("Could not copy settings JSON", "warn");
    }
  };

  const handleImportSubmit = async () => {
    if (!importText.trim()) {
      onToast("Paste a settings JSON snapshot first", "warn");
      return;
    }
    try {
      await onImportJson(importText);
      setImportText("");
      setImportOpen(false);
      onToast("Settings imported and saved", "ok");
    } catch (err) {
      onToast(typeof err === "string" ? err : "Invalid settings JSON", "warn");
    }
  };

  const handleResetClick = async () => {
    if (!confirmReset) {
      setConfirmReset(true);
      window.setTimeout(() => setConfirmReset(false), 3600);
      return;
    }
    setConfirmReset(false);
    try {
      await onResetDefaults();
      onToast("Defaults restored", "ok");
    } catch {
      onToast("Failed to reset defaults", "warn");
    }
  };

  const pauseSummary = !runtimeStatus.master_enabled
    ? "Manually paused"
    : runtimeStatus.pause_state.matched_reason
      ? runtimeStatus.pause_state.matched_reason
      : "Active";

  const showMacAccessRow = permissionStatus.platform.toLowerCase().includes("mac");

  return (
    <main className="system-layout" aria-label="System daemon and exclusion settings">
      {/* Hero Card — Per-App Exclusions */}
      <G2Surface radius={26} smoothing={0.6} className="bento-card system-card">
        <div className="card-header">
          <div className="card-title-row">
            <IconHalo tone="accent" size={40}>
              <Gamepad2 size={17} strokeWidth={2} aria-hidden="true" />
            </IconHalo>
            <div>
              <h2 className="card-title">Per-app exclusions</h2>
              <p className="card-subtitle">
                Automatically pause Glide in games or creative tools
              </p>
            </div>
          </div>
          <OvershootToggle
            label=""
            checked={exclusionConfig.enabled}
            onChange={(enabled) => onExclusionConfigChange({ ...exclusionConfig, enabled })}
          />
        </div>

        <div className="toggles-stack">
          <OvershootToggle
            label="Pause in fullscreen apps"
            description="Off by default so fullscreen videos still scrub cleanly"
            checked={exclusionConfig.pause_all_in_fullscreen}
            onChange={(pause_all_in_fullscreen) =>
              onExclusionConfigChange({ ...exclusionConfig, pause_all_in_fullscreen })
            }
          />
        </div>

        <div className="toggle-divider" />

        <div className="sys-section-head">
          <span className="sys-section-label">Running apps quick-add</span>
          <button
            type="button"
            className="sys-link-btn tactile-press"
            onClick={addPresets}
            title="Add starter rules for Minecraft, Valorant, CS2, and Blender"
          >
            <Plus size={12} strokeWidth={2.4} aria-hidden="true" />
            <span>Add gaming presets</span>
          </button>
        </div>

        <div className="running-chips-wrap">
          {runningApps.length === 0 ? (
            <span className="sys-empty-inline">No running desktop apps detected yet</span>
          ) : (
            runningApps.slice(0, 12).map((app) => {
              const ident = cleanAppIdentifier(app, fg);
              const added = existingIds.has(ident.toLowerCase());
              const cleanName = app.name.replace(/^\u200e/, "");
              return (
                <button
                  key={app.id}
                  type="button"
                  disabled={added}
                  className={`running-app-chip tactile-press ${added ? "is-added" : ""}`}
                  onClick={() => addRule(cleanName, ident)}
                  title={
                    added
                      ? `${cleanName} already excluded`
                      : `Exclude ${cleanName} (${ident})`
                  }
                >
                  <span className="running-chip-name">{cleanName}</span>
                  <span className="running-chip-action">
                    {added ? (
                      <Check size={12} strokeWidth={2.4} aria-hidden="true" />
                    ) : (
                      <Plus size={12} strokeWidth={2.4} aria-hidden="true" />
                    )}
                    <span>{added ? "Added" : "Exclude"}</span>
                  </span>
                </button>
              );
            })
          )}
        </div>

        <form className="manual-rule-form" onSubmit={handleManualAdd}>
          <input
            type="text"
            className="sys-input"
            value={customId}
            onChange={(e) => setCustomId(e.target.value)}
            placeholder="Bundle ID or .exe (e.g. minecraft.exe)"
            aria-label="App bundle ID or executable name"
          />
          <input
            type="text"
            className="sys-input sys-input-name"
            value={customName}
            onChange={(e) => setCustomName(e.target.value)}
            placeholder="Display name"
            aria-label="Optional app display name"
          />
          <button type="submit" className="sys-add-btn tactile-press" disabled={!customId.trim()}>
            <Plus size={14} strokeWidth={2.2} aria-hidden="true" />
            <span>Add</span>
          </button>
        </form>

        <div className="toggle-divider" />
        <div className="sys-section-head">
          <span className="sys-section-label">Active exclusion rules</span>
          <span className="app-count-pill tabular">
            {exclusionConfig.rules.length}{" "}
            {exclusionConfig.rules.length === 1 ? "rule" : "rules"}
          </span>
        </div>

        {exclusionConfig.rules.length === 0 ? (
          <div className="rules-empty-box">
            No app rules yet. Click any running app chip above or enter a bundle ID or executable name.
          </div>
        ) : (
          <div className="rules-list">
            {exclusionConfig.rules.map((rule) => (
              <div key={rule.id} className="rule-row">
                <div className="rule-meta">
                  <span className="rule-name">{rule.app_name}</span>
                  <span className="rule-id">{rule.identifier}</span>
                </div>

                <div className="rule-chips">
                  <button
                    type="button"
                    aria-pressed={rule.pause_rails}
                    className={`rule-chip tactile-press ${rule.pause_rails ? "is-paused" : ""}`}
                    onClick={() => toggleRuleField(rule.id, "pause_rails")}
                  >
                    Rails
                  </button>
                  <button
                    type="button"
                    aria-pressed={rule.pause_anchor}
                    className={`rule-chip tactile-press ${rule.pause_anchor ? "is-paused" : ""}`}
                    onClick={() => toggleRuleField(rule.id, "pause_anchor")}
                  >
                    Anchor
                  </button>
                  <button
                    type="button"
                    aria-pressed={rule.pause_glider}
                    className={`rule-chip tactile-press ${rule.pause_glider ? "is-paused" : ""}`}
                    onClick={() => toggleRuleField(rule.id, "pause_glider")}
                  >
                    Glider
                  </button>
                  <button
                    type="button"
                    className="rule-delete-btn tactile-press"
                    onClick={() => removeRule(rule.id, rule.app_name)}
                    aria-label={`Remove exclusion rule for ${rule.app_name}`}
                    title={`Remove ${rule.app_name}`}
                  >
                    <Trash2 size={14} strokeWidth={2} aria-hidden="true" />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </G2Surface>

      {/* Right Column — Accent Palette, Daemon & Backup */}
      <div className="system-side-stack">
        {/* Accent Palette Swatch Card */}
        <G2Surface radius={26} smoothing={0.6} className="bento-card system-card">
          <div className="card-header">
            <div className="card-title-row">
              <IconHalo tone="plum" size={40}>
                <Palette size={17} strokeWidth={2} aria-hidden="true" />
              </IconHalo>
              <div>
                <h2 className="card-title">Accent palette</h2>
                <p className="card-subtitle">Applied across Studio, HUD, and App Glider</p>
              </div>
            </div>
          </div>

          <div className="accent-swatch-grid" role="group" aria-label="Accent color palette">
            {ACCENT_PALETTES.map((p) => (
              <ScallopedSwatch
                key={p.id}
                label={p.label}
                color={isLightTheme ? p.lightSwatch : p.darkSwatch}
                selected={accentPalette === p.id}
                onClick={() => onAccentPaletteChange(p.id)}
              />
            ))}
          </div>
        </G2Surface>

        {/* Background & Daemon Card */}
        <G2Surface radius={26} smoothing={0.6} className="bento-card system-card">
          <div className="card-header">
            <div className="card-title-row">
              <IconHalo tone="teal" size={40}>
                <Keyboard size={17} strokeWidth={2} aria-hidden="true" />
              </IconHalo>
              <div>
                <h2 className="card-title">Background &amp; daemon</h2>
                <p className="card-subtitle">Tray residency, login startup, panic key</p>
              </div>
            </div>
          </div>

          <div className="toggles-stack">
            <OvershootToggle
              label="Keep running in menu bar / tray"
              description="Closing the window hides Glide instead of quitting"
              checked={minimizeToTray}
              onChange={onMinimizeToTrayChange}
            />
            <OvershootToggle
              label="Launch at login"
              description="Start Glide silently when you sign in"
              checked={launchAtLogin}
              onChange={onLaunchAtLoginChange}
            />
          </div>

          <div className="toggle-divider" />

          <div className="panic-shortcut-box">
            <div className="panic-top-row">
              <span className="toggle-label">Emergency panic shortcut</span>
              <span className="shortcut-kbd tabular">
                {formatShortcutLabel(panicShortcut, permissionStatus.platform)}
              </span>
            </div>
            <span className="toggle-desc">
              Instantly pauses Glide and releases cursor lock anywhere
            </span>
            {runtimeStatus.panic_shortcut_error && (
              <span className="panic-warn">{runtimeStatus.panic_shortcut_error}</span>
            )}
          </div>
        </G2Surface>

        {/* Backup & Diagnostics Card */}
        <G2Surface radius={26} smoothing={0.6} className="bento-card system-card">
          <div className="card-header">
            <div className="card-title-row">
              <IconHalo tone="lime" size={40}>
                <ShieldCheck size={17} strokeWidth={2} aria-hidden="true" />
              </IconHalo>
              <div>
                <h2 className="card-title">Backup &amp; diagnostics</h2>
                <p className="card-subtitle">Live foreground state and JSON snapshots</p>
              </div>
            </div>
          </div>

          <dl className="diag-list">
            <div className="inspector-row">
              <dt>Foreground app</dt>
              <dd>{fg ? fg.name.replace(/^\u200e/, "") : "Waiting"}</dd>
            </div>
            {fg && (
              <div className="inspector-row">
                <dt>Identifier</dt>
                <dd className="diag-ident">{fg.identifier}</dd>
              </div>
            )}
            <div className="inspector-row">
              <dt>Active status</dt>
              <dd>
                <span
                  className={`meta-chip ${
                    runtimeStatus.master_enabled &&
                    !runtimeStatus.pause_state.rails_paused &&
                    !runtimeStatus.pause_state.anchor_paused &&
                    !runtimeStatus.pause_state.glider_paused
                      ? "is-good"
                      : "is-coral"
                  }`}
                >
                  {pauseSummary}
                </span>
              </dd>
            </div>
            {showMacAccessRow && (
              <div className="inspector-row">
                <dt>Accessibility</dt>
                <dd>
                  {permissionStatus.accessibility_granted ? (
                    <span className="meta-chip is-good">Granted</span>
                  ) : (
                    <button
                      type="button"
                      className="inline-grant-btn tactile-press"
                      onClick={onRequestAccessibility}
                    >
                      <ShieldOff size={12} strokeWidth={2} aria-hidden="true" />
                      <span>Grant</span>
                    </button>
                  )}
                </dd>
              </div>
            )}
          </dl>

          <div className="toggle-divider" />

          <div className="backup-btn-grid">
            <button
              type="button"
              className="sys-action-btn tactile-press"
              onClick={() => void handleCopyBackup()}
            >
              {copiedBackup ? (
                <Check size={13} strokeWidth={2.2} aria-hidden="true" />
              ) : (
                <Copy size={13} strokeWidth={2} aria-hidden="true" />
              )}
              <span>{copiedBackup ? "Copied" : "Copy backup"}</span>
            </button>

            <button
              type="button"
              className="sys-action-btn tactile-press"
              onClick={() => setImportOpen((v) => !v)}
            >
              <Upload size={13} strokeWidth={2} aria-hidden="true" />
              <span>Import JSON</span>
            </button>
          </div>

          {importOpen && (
            <div className="import-box">
              <textarea
                className="sys-textarea"
                rows={4}
                value={importText}
                onChange={(e) => setImportText(e.target.value)}
                placeholder="Paste Glide settings.json contents here"
                aria-label="Settings JSON import text"
              />
              <button
                type="button"
                className="sys-add-btn import-apply-btn tactile-press"
                onClick={() => void handleImportSubmit()}
              >
                <Download size={13} strokeWidth={2} aria-hidden="true" />
                <span>Apply backup</span>
              </button>
            </div>
          )}

          <button
            type="button"
            className={`reset-all-btn tactile-press ${confirmReset ? "is-confirm" : ""}`}
            onClick={() => void handleResetClick()}
          >
            <RotateCcw size={13} strokeWidth={2} aria-hidden="true" />
            <span>{confirmReset ? "Confirm reset all defaults" : "Reset all defaults"}</span>
          </button>
        </G2Surface>
      </div>
    </main>
  );
}
