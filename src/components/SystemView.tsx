import { useState } from "react";
import {
  Check,
  Copy,
  Download,
  Gamepad2,
  Keyboard,
  Plus,
  RotateCcw,
  ShieldCheck,
  ShieldOff,
  Trash2,
  Upload,
} from "lucide-react";
import { G2Surface } from "../ui/G2Surface";
import { OvershootToggle } from "../ui/OvershootToggle";
import {
  PRESET_GAMING_RULES,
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
  onExclusionConfigChange: (next: ExclusionConfig) => void;
  onMinimizeToTrayChange: (next: boolean) => void;
  onLaunchAtLoginChange: (next: boolean) => void;
  onRequestAccessibility: () => void;
  onExportJson: () => Promise<string>;
  onImportJson: (json: string) => Promise<void>;
  onResetDefaults: () => Promise<void>;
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
  const isMac = platform.toLowerCase().includes("mac") ||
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
  onExclusionConfigChange,
  onMinimizeToTrayChange,
  onLaunchAtLoginChange,
  onRequestAccessibility,
  onExportJson,
  onImportJson,
  onResetDefaults,
}: SystemViewProps) {
  const [customId, setCustomId] = useState("");
  const [customName, setCustomName] = useState("");
  const [importOpen, setImportOpen] = useState(false);
  const [importText, setImportText] = useState("");
  const [backupMessage, setBackupMessage] = useState<string | null>(null);
  const [backupError, setBackupError] = useState<string | null>(null);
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
  };

  const addPresets = () => {
    const merged = [...exclusionConfig.rules];
    for (const preset of PRESET_GAMING_RULES) {
      if (!existingIds.has(preset.identifier.toLowerCase())) {
        merged.push(preset);
      }
    }
    onExclusionConfigChange({ ...exclusionConfig, rules: merged });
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

  const removeRule = (id: string) => {
    onExclusionConfigChange({
      ...exclusionConfig,
      rules: exclusionConfig.rules.filter((r) => r.id !== id),
    });
  };

  const handleManualAdd = (e: React.FormEvent) => {
    e.preventDefault();
    if (!customId.trim()) return;
    addRule(customName, customId);
    setCustomId("");
    setCustomName("");
  };

  const handleCopyBackup = async () => {
    setBackupError(null);
    try {
      const json = await onExportJson();
      await navigator.clipboard.writeText(json);
      setCopiedBackup(true);
      setBackupMessage("Copied JSON backup to clipboard");
      window.setTimeout(() => {
        setCopiedBackup(false);
        setBackupMessage(null);
      }, 2200);
    } catch {
      setBackupError("Could not copy settings JSON to clipboard.");
    }
  };

  const handleImportSubmit = async () => {
    setBackupError(null);
    setBackupMessage(null);
    if (!importText.trim()) {
      setBackupError("Paste a Glide settings JSON snapshot first.");
      return;
    }
    try {
      await onImportJson(importText);
      setImportText("");
      setImportOpen(false);
      setBackupMessage("Settings imported and saved");
      window.setTimeout(() => setBackupMessage(null), 2400);
    } catch (err) {
      setBackupError(typeof err === "string" ? err : "Invalid settings JSON.");
    }
  };

  const handleResetClick = async () => {
    if (!confirmReset) {
      setConfirmReset(true);
      window.setTimeout(() => setConfirmReset(false), 3600);
      return;
    }
    setConfirmReset(false);
    setBackupError(null);
    try {
      await onResetDefaults();
      setBackupMessage("Restored default settings");
      window.setTimeout(() => setBackupMessage(null), 2200);
    } catch {
      setBackupError("Failed to reset defaults.");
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
      <G2Surface radius={26} smoothing={0.6} className="bento-card system-hero-card">
        <div className="card-header">
          <div className="card-title-row">
            <span className="icon-badge icon-primary">
              <Gamepad2 size={16} strokeWidth={2} aria-hidden="true" />
            </span>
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

        {/* Live Running App Quick-Add Strip */}
        <div className="sys-section-head">
          <span className="sys-section-label">Running apps quick-add</span>
          <button
            type="button"
            className="sys-link-btn"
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
                  className={`running-app-chip ${added ? "is-added" : ""}`}
                  onClick={() => addRule(cleanName, ident)}
                  title={added ? `${cleanName} already excluded` : `Exclude ${cleanName} (${ident})`}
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

        {/* Manual Bundle ID / .exe Form */}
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
          <button type="submit" className="sys-add-btn" disabled={!customId.trim()}>
            <Plus size={14} strokeWidth={2.2} aria-hidden="true" />
            <span>Add</span>
          </button>
        </form>

        {/* Active Rules List */}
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
            No app rules yet. Click any running app chip above or enter a bundle ID / executable name.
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
                    className={`rule-chip ${rule.pause_rails ? "is-paused" : ""}`}
                    onClick={() => toggleRuleField(rule.id, "pause_rails")}
                  >
                    Rails
                  </button>
                  <button
                    type="button"
                    aria-pressed={rule.pause_anchor}
                    className={`rule-chip ${rule.pause_anchor ? "is-paused" : ""}`}
                    onClick={() => toggleRuleField(rule.id, "pause_anchor")}
                  >
                    Anchor
                  </button>
                  <button
                    type="button"
                    aria-pressed={rule.pause_glider}
                    className={`rule-chip ${rule.pause_glider ? "is-paused" : ""}`}
                    onClick={() => toggleRuleField(rule.id, "pause_glider")}
                  >
                    Glider
                  </button>
                  <button
                    type="button"
                    className="rule-delete-btn"
                    onClick={() => removeRule(rule.id)}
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

      {/* Right Column — Daemon & Backup */}
      <div className="system-side-stack">
        {/* Background & Daemon Card */}
        <G2Surface radius={26} smoothing={0.6} className="bento-card">
          <div className="card-header">
            <div className="card-title-row">
              <span className="icon-badge icon-teal">
                <Keyboard size={16} strokeWidth={2} aria-hidden="true" />
              </span>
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
        <G2Surface radius={26} smoothing={0.6} className="bento-card">
          <div className="card-header">
            <div className="card-title-row">
              <span className="icon-badge icon-lime">
                <ShieldCheck size={16} strokeWidth={2} aria-hidden="true" />
              </span>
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
                      className="inline-grant-btn"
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
            <button type="button" className="sys-action-btn" onClick={() => void handleCopyBackup()}>
              {copiedBackup ? (
                <Check size={13} strokeWidth={2.2} aria-hidden="true" />
              ) : (
                <Copy size={13} strokeWidth={2} aria-hidden="true" />
              )}
              <span>{copiedBackup ? "Copied" : "Copy JSON backup"}</span>
            </button>

            <button
              type="button"
              className="sys-action-btn"
              onClick={() => {
                setImportOpen((v) => !v);
                setBackupError(null);
              }}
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
                className="sys-add-btn import-apply-btn"
                onClick={() => void handleImportSubmit()}
              >
                <Download size={13} strokeWidth={2} aria-hidden="true" />
                <span>Apply backup</span>
              </button>
            </div>
          )}

          <button
            type="button"
            className={`reset-all-btn ${confirmReset ? "is-confirm" : ""}`}
            onClick={() => void handleResetClick()}
          >
            <RotateCcw size={13} strokeWidth={2} aria-hidden="true" />
            <span>{confirmReset ? "Confirm reset all defaults" : "Reset all defaults"}</span>
          </button>

          {backupMessage && <p className="sys-feedback is-ok">{backupMessage}</p>}
          {backupError && <p className="sys-feedback is-err">{backupError}</p>}
        </G2Surface>
      </div>
    </main>
  );
}
