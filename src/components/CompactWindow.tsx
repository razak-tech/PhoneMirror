import { getThemePalette } from "../themes";
import type { AppSnapshot, Settings } from "../types";
import { BrandIcon, CloseIcon, GearIcon, PhoneGlyph, WarningGlyph } from "./Icons";
import { SettingsContent } from "./SettingsDrawer";

interface CompactWindowProps {
  snapshot: AppSnapshot;
  settingsOpen: boolean;
  onToggleSettings: (open: boolean) => void;
  onStartMirror: () => void;
  onUpdateSettings: (next: Settings, toast?: string) => void;
  onVolumeChange: (volume: number, persist: boolean) => void;
  onHideToTray: () => void;
  onQuit: () => void;
}

export function CompactWindow({
  snapshot,
  settingsOpen,
  onToggleSettings,
  onStartMirror,
  onUpdateSettings,
  onVolumeChange,
  onHideToTray,
  onQuit,
}: CompactWindowProps) {
  const { device, settings, lastError } = snapshot;
  const theme = getThemePalette(settings.accentTheme);
  const framingLabel = (settings.quickCrop || settings.cropEnabled) ? "Cropped" : "Full Screen";

  if (settingsOpen) {
    return (
      <div className="settings-panel compact-settings">
        <header
          data-tauri-drag-region
          className="flex shrink-0 items-center justify-between"
        >
          <div className="flex items-center gap-2 pointer-events-none">
            <BrandIcon size={15} />
            <span className="text-[12.5px] font-semibold tracking-[-0.015em]">Settings</span>
          </div>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => onToggleSettings(false)}
              className="cursor-pointer rounded-[7px] bg-[var(--zn-active)] px-2.5 py-1 text-[11px] font-medium text-[var(--zn-text)] transition-colors hover:bg-[var(--zn-hover)]"
            >
              Done
            </button>
            <button
              type="button"
              onClick={onHideToTray}
              title="Hide to System Tray"
              className="inline-flex h-6 w-[26px] cursor-pointer items-center justify-center rounded-[6px] text-[var(--zn-text-secondary)] transition-colors hover:bg-red-500/20 hover:text-red-300"
            >
              <CloseIcon />
            </button>
          </div>
        </header>
        <SettingsContent
          settings={settings}
          onUpdate={onUpdateSettings}
          onVolumeChange={onVolumeChange}
          onQuit={onQuit}
        />
      </div>
    );
  }

  return (
    <div className="settings-panel compact-settings">
      <header
        data-tauri-drag-region
        className="flex h-9 shrink-0 items-center justify-between pl-3.5 pr-2"
      >
        <div className="flex items-center gap-2 pointer-events-none">
          <BrandIcon size={15} />
          <span className="text-[12.5px] font-semibold tracking-[-0.015em]">PhoneMirror</span>
        </div>
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => onToggleSettings(true)}
            title="Settings"
            className="inline-flex h-6 w-[26px] cursor-pointer items-center justify-center rounded-[6px] text-[var(--zn-text-secondary)] transition-colors hover:bg-[var(--zn-hover)] hover:text-[var(--zn-text)]"
          >
            <GearIcon />
          </button>
          <button
            type="button"
            onClick={onHideToTray}
            title="Hide to System Tray"
            className="inline-flex h-6 w-[26px] cursor-pointer items-center justify-center rounded-[6px] text-[var(--zn-text-secondary)] transition-colors hover:bg-red-500/20 hover:text-red-300"
          >
            <CloseIcon />
          </button>
        </div>
      </header>

      <main className="flex flex-1 flex-col items-center justify-center gap-2 px-6 text-center">
        {device.kind === "unauthorized" ? (
          <>
            <div className="flex items-center justify-center text-[#f59e0b]">
              <WarningGlyph />
            </div>
            <h1 className="m-0 text-[18px] font-semibold tracking-[-0.025em] text-[var(--zn-text)]">
              Allow USB Debugging
            </h1>
            <p className="m-0 text-[12px] leading-[1.5] text-[var(--zn-text-secondary)]">
              Phone detected ({device.serial}). Tap Allow on your phone and check "Always allow
              from this computer".
            </p>
          </>
        ) : device.kind === "connected" ? (
          <>
            <div className="flex h-12 w-12 items-center justify-center rounded-[14px] border border-[var(--zn-accent-border)] bg-[var(--zn-accent-soft)] text-[var(--zn-accent)]">
              <PhoneGlyph />
            </div>
            <div className="inline-flex items-center gap-1.5 rounded-full border border-[var(--zn-border)] bg-[var(--zn-panel-elevated)] px-2.5 py-0.5 text-[10.5px] font-medium text-[var(--zn-text-secondary)]">
              <span className="h-1.5 w-1.5 rounded-full bg-[var(--zn-accent)]" />
              Phone Detected
            </div>
            <h1 className="m-0 max-w-full truncate text-[18px] font-semibold tracking-[-0.025em] text-[var(--zn-text)]">
              {device.name}
            </h1>
            <p className="m-0 text-[12px] leading-[1.45] text-[var(--zn-text-secondary)]">
              Do you want to open your phone screen?
            </p>
            <div className="mt-1.5 flex w-full justify-center gap-2">
              <button
                type="button"
                onClick={onStartMirror}
                className="flex-1 cursor-pointer rounded-[9px] bg-[var(--zn-accent)] px-4 py-2 text-[12px] font-semibold text-[var(--zn-accent-fg)] transition-opacity hover:opacity-90"
              >
                Open Screen
              </button>
              <button
                type="button"
                onClick={onHideToTray}
                className="flex-1 cursor-pointer rounded-[9px] border border-[var(--zn-border-strong)] bg-[var(--zn-hover)] px-4 py-2 text-[12px] font-medium text-[var(--zn-text)] transition-colors hover:bg-[var(--zn-active)]"
              >
                Not Now
              </button>
            </div>
          </>
        ) : (
          <>
            <div className="flex items-center justify-center text-[var(--zn-accent)]">
              <PhoneGlyph />
            </div>
            <h1 className="m-0 text-[18px] font-semibold tracking-[-0.025em] text-[var(--zn-text)]">
              Connect Your Phone
            </h1>
            <p className="m-0 text-[12px] leading-[1.5] text-[var(--zn-text-secondary)]">
              {settings.autoMirrorOnConnect
                ? "Plug in your USB cable. PhoneMirror detects your device automatically and opens your mirrored screen."
                : "Plug in your USB cable. PhoneMirror detects your device automatically and asks before opening."}
            </p>
            <div className="mt-1.5 flex w-full justify-center gap-2">
              <button
                type="button"
                onClick={() => onToggleSettings(true)}
                className="flex-1 cursor-pointer rounded-[9px] border border-[var(--zn-border-strong)] bg-[var(--zn-hover)] px-4 py-2 text-[12px] font-medium text-[var(--zn-text)] transition-colors hover:bg-[var(--zn-active)]"
              >
                Settings
              </button>
              <button
                type="button"
                onClick={onQuit}
                className="cursor-pointer rounded-[9px] border border-[var(--zn-border)] bg-transparent px-3.5 py-2 text-[12px] font-medium text-[var(--zn-text-secondary)] transition-colors hover:bg-red-500/15 hover:text-[var(--zn-danger)]"
              >
                Quit
              </button>
            </div>
          </>
        )}

        {lastError && (
          <p className="m-0 text-[11px] text-[var(--zn-danger)]" title={lastError}>
            {lastError}
          </p>
        )}
      </main>

      <footer className="flex shrink-0 items-center justify-between px-4 py-[9px] text-[11px] text-[var(--zn-muted)]">
        {device.kind === "unauthorized" ? (
          <>
            <span>Waiting for permission</span>
            <span>ADB 37.0.4</span>
          </>
        ) : (
          <>
            <span>
              {theme.name} / {framingLabel}
            </span>
            <span>{device.kind === "connected" ? "USB Ready" : "Watching USB"}</span>
          </>
        )}
      </footer>
    </div>
  );
}
