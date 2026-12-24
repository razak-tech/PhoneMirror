import { useState } from "react";
import { ACCENT_THEMES, THEMES } from "../themes";
import type { Settings } from "../types";
import { useVolumeWheel } from "../useVolumeWheel";
import { CloseIcon } from "./Icons";

interface SettingsContentProps {
  settings: Settings;
  onUpdate: (next: Settings, toast?: string) => void;
  onVolumeChange: (volume: number, persist: boolean) => void;
  onEditCrop?: () => void;
  onQuit: () => void;
}

const sections = ["Display", "Audio", "Phone", "Preferences"] as const;
type Section = typeof sections[number];
type Flag = { [K in keyof Settings]: Settings[K] extends boolean ? K : never }[keyof Settings];

export function SettingsContent({ settings, onUpdate, onVolumeChange, onEditCrop, onQuit }: SettingsContentProps) {
  const [section, setSection] = useState<Section>("Display");
  const level = settings.enableAudio ? settings.volume : 0;
  const volumeRef = useVolumeWheel(settings, onVolumeChange);

  function toggle(key: Flag, name: string, detail?: string) {
    const active = settings[key];
    return (
      <button type="button" className="settings-switch" role="switch" aria-checked={active}
        aria-label={name} onClick={() => {
          const next = { ...settings, [key]: !active };
          if (key === "enableAudio" && !active && !next.volume) next.volume = 50;
          if (key === "showCropButton" || key === "cropEnabled") next.quickCrop = false;
          onUpdate(next);
        }}>
        <span>{name}{detail && <small>{detail}</small>}</span>
        <span className="switch-track" aria-hidden="true" />
      </button>
    );
  }

  return (
    <div className="settings-body">
      <nav className="settings-nav zn-scroll" aria-label="Settings sections">
        {sections.map((name) => (
          <button type="button" key={name} aria-current={section === name ? "page" : undefined}
            onClick={() => setSection(name)}><span>{name}</span></button>
        ))}
      </nav>
      <section key={section} className="settings-page zn-scroll" aria-label={section}>
        {section === "Display" && (
          <>
            <h3>Screen and video</h3>
            <label className="settings-field">Video quality
              <select value={settings.videoMbps} onChange={(e) => {
                const videoMbps = Number(e.target.value) as Settings["videoMbps"];
                onUpdate({ ...settings, videoMbps }, `Video quality · ${videoMbps} Mbps`);
              }}>
                <option value="8">Standard · 8 Mbps</option>
                <option value="24">High · 24 Mbps</option>
                <option value="40">Ultra · 40 Mbps</option>
              </select>
            </label>
            {toggle("startMaximized", "Start maximized")}
            {settings.quickCrop && <button className="settings-action" onClick={() => onUpdate({ ...settings, quickCrop: false })}>Exit quick crop</button>}
            {toggle("cropEnabled", "Crop screen", settings.customCrop ? "Custom area" : "Centered 16:9")}
            {onEditCrop ? (
              <button type="button" className="settings-action" onClick={onEditCrop}>Preview & edit crop</button>
            ) : <small>Open the phone screen to edit the crop.</small>}
          </>
        )}
        {section === "Audio" && (
          <>
            <h3>Phone audio</h3>
            {toggle("enableAudio", "Play sound on this PC")}
            <div className="settings-level" ref={volumeRef}>
              <label htmlFor="settings-volume">Volume <output>{level}%</output></label>
              <input id="settings-volume" type="range" min="0" max="100" value={level}
                onChange={(e) => onVolumeChange(Number(e.target.value), false)}
                onPointerUp={(e) => onVolumeChange(Number(e.currentTarget.value), true)}
                onKeyUp={(e) => onVolumeChange(Number(e.currentTarget.value), true)}
                className="zn-slider w-full"
                style={{ background: `linear-gradient(to right, var(--zn-accent) ${level}%, var(--zn-active) 0)` }}
              />
            </div>
            {toggle("reverseVolumeWheel", "Reverse volume wheel",
              settings.reverseVolumeWheel ? "Scroll down to increase volume" : "Scroll up to increase volume")}
            <div className="shortcut-row">Increase volume <kbd>Ctrl + ↑</kbd></div>
            <div className="shortcut-row">Decrease volume <kbd>Ctrl + ↓</kbd></div>
            <div className="shortcut-row">Mute / unmute <kbd>Ctrl + M</kbd></div>
          </>
        )}
        {section === "Phone" && (
          <>
            <h3>Phone display</h3>
            {toggle("turnScreenOff", "Turn phone screen off", "Keep mirroring while the phone display is dark")}
            {toggle("stayAwake", "Keep phone awake", "Prevent sleep while connected by USB")}
            <h3>Sidebar and keyboard</h3>
            {toggle("showCropButton", "Crop button", "Toggle the centered 16:9 crop in the sidebar")}
            {toggle("appShortcuts", "App shortcuts", "Show pinned apps in the sidebar")}
            <div className="shortcut-row">Full screen <kbd>F11</kbd></div>
            <div className="shortcut-row">Exit full screen <kbd>Esc</kbd></div>
            <div className="shortcut-row">Phone back <kbd>Backspace</kbd></div>
          </>
        )}
        {section === "Preferences" && (
          <>
            <h3>Appearance and startup</h3>
            <label className="settings-field">Theme
              <select value={settings.theme} onChange={(e) => {
                const theme = THEMES.find(t => t.key === e.target.value);
                if (theme) onUpdate({ ...settings, theme: theme.key, accentTheme: theme.accent });
              }}>
                {THEMES.map(theme => <option key={theme.key} value={theme.key}>{theme.name}</option>)}
              </select>
            </label>
            <label className="settings-field">Accent color
              <select value={settings.accentTheme} onChange={(e) => {
                const theme = ACCENT_THEMES.find(t => t.key === e.target.value);
                if (theme) onUpdate({ ...settings, accentTheme: theme.key });
              }}>
                {ACCENT_THEMES.map(theme => <option key={theme.key} value={theme.key}>{theme.name}</option>)}
              </select>
            </label>
            {toggle("autoMirrorOnConnect", "Auto-open on connect", "Skip the connection prompt")}
            {toggle("startWithWindows", "Start with Windows")}
            <button type="button" className="settings-action quit" onClick={onQuit}>Quit PhoneMirror</button>
          </>
        )}
      </section>
    </div>
  );
}

export function SettingsDrawer({ onClose, ...props }: SettingsContentProps & { onClose: () => void }) {
  return (
    <aside aria-label="Settings" className="settings-panel">
      <header>
        <h2>Settings</h2>
        <button type="button" onClick={onClose} title="Close Settings" className="rail-btn">
          <CloseIcon size={16} />
        </button>
      </header>
      <SettingsContent {...props} />
    </aside>
  );
}
