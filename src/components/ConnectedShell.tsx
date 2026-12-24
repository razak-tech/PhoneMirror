import { useEffect, useMemo, useRef, useState } from "react";
import type { AppSnapshot, PhoneApp, Settings, ViewportRect } from "../types";
import {
  AudioIcon,
  BrandIcon,
  CloseIcon,
  CropIcon,
  CollapseRightIcon,
  ExpandLeftIcon,
  FullscreenIcon,
  GearIcon,
  MaximizeIcon,
  MinimizeIcon,
  MoonIcon,
  MoreDotsIcon,
  PowerIcon,
  RestoreIcon,
} from "./Icons";
import { MoreAppsPopover } from "./MoreAppsPopover";
import { CropEditor } from "./CropEditor";
import { useVolumeWheel } from "../useVolumeWheel";
import { SettingsDrawer } from "./SettingsDrawer";

interface ConnectedShellProps {
  snapshot: AppSnapshot;
  settingsOpen: boolean;
  moreAppsOpen: boolean;
  toastText: string | null;
  onToggleSettings: () => void;
  onCloseSettings: () => void;
  onToggleMoreApps: () => void;
  onCloseMoreApps: () => void;
  onUpdateSettings: (next: Settings, toast?: string) => void;
  onVolumeChange: (volume: number, persist: boolean) => void;
  onToggleMaximize: () => void;
  onToggleTrueFullscreen: () => void;
  onTogglePanel: () => void;
  onNavigate: (action: string) => void;
  onLaunchApp: (app: PhoneApp) => void;
  onTogglePinApp: (packageName: string) => void;
  onRefreshApps: () => void;
  onSyncViewport: (rect: ViewportRect) => void;
  onStopMirror: () => void;
  onMinimize: () => void;
  onHideToTray: () => void;
  onQuit: () => void;
}

export function ConnectedShell({
  snapshot,
  settingsOpen,
  moreAppsOpen,
  toastText,
  onToggleSettings,
  onCloseSettings,
  onToggleMoreApps,
  onCloseMoreApps,
  onUpdateSettings,
  onVolumeChange,
  onToggleMaximize,
  onToggleTrueFullscreen,
  onTogglePanel,
  onNavigate,
  onLaunchApp,
  onTogglePinApp,
  onRefreshApps,
  onSyncViewport,
  onStopMirror,
  onMinimize,
  onHideToTray,
  onQuit,
}: ConnectedShellProps) {
  const viewportRef = useRef<HTMLDivElement | null>(null);
  const {
    device,
    settings,
    installedApps,
    startingMirror,
    isMaximized,
    trueFullscreen,
  } = snapshot;

  const deviceName = device.kind === "connected" ? device.name : "Connected Phone";
  const effectiveVolume = settings.enableAudio ? settings.volume : 0;

  const [collapsed, setCollapsed] = useState(false);
  const [volumeOpen, setVolumeOpen] = useState(false);
  const volumeRef = useVolumeWheel(settings, onVolumeChange);
  const settingsRef = useRef<HTMLDivElement>(null);
  const popupRef = useRef<HTMLDivElement>(null);
  const [editing, setEditing] = useState(false);
  const showEditor = editing && settingsOpen && !trueFullscreen;
  useEffect(() => {
    if (!settingsOpen || trueFullscreen) setEditing(false);
  }, [settingsOpen, trueFullscreen]);

  const railVisible = !collapsed && !showEditor && !trueFullscreen;
  useEffect(() => {
    if (!railVisible) setVolumeOpen(false);
  }, [railVisible]);

  useEffect(() => {
    if (!volumeOpen) return;
    const close = () => setVolumeOpen(false);
    const outside = (e: PointerEvent) => {
      if (!volumeRef.current?.contains(e.target as Node)) close();
    };
    const escape = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopImmediatePropagation();
        close();
      }
    };
    window.addEventListener("pointerdown", outside, true);
    window.addEventListener("keydown", escape, true);
    window.addEventListener("blur", close);
    return () => {
      window.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("keydown", escape, true);
      window.removeEventListener("blur", close);
    };
  }, [volumeOpen]);

  const serial = device.kind === "connected" ? device.serial : null;
  useEffect(() => {
    if (settings.appShortcuts && serial && installedApps.length === 0) onRefreshApps();
  }, [settings.appShortcuts, serial, installedApps.length, onRefreshApps]);

  const pinnedApps = useMemo(() => {
    const byPkg = new Map(installedApps.map((a) => [a.packageName, a]));
    const resolved = settings.pinnedPackages
      .map((pkg) => byPkg.get(pkg))
      .filter((a): a is PhoneApp => Boolean(a));
    if (resolved.length > 0) return resolved;
    return installedApps.slice(0, 5);
  }, [installedApps, settings.pinnedPackages]);

  // Continuously sync exact viewport bounds to Rust -> Win32 SetWindowPos for scrcpy
  useEffect(() => {
    const el = viewportRef.current;
    if (!el) return;

    let rafId = 0;
    const reportBounds = () => {
      cancelAnimationFrame(rafId);
      rafId = requestAnimationFrame(() => {
        const rect = el.getBoundingClientRect();
        if (rect.width >= 60 && rect.height >= 60) {
          const popup = (settingsRef.current ?? popupRef.current)?.getBoundingClientRect();
          onSyncViewport({
            overlayBounds: popup && popup.left < rect.right
              ? [popup.left - rect.left, popup.top - rect.top, popup.right - rect.left, popup.bottom - rect.top]
              : undefined,
            x: rect.left,
            y: rect.top,
            width: rect.width,
            height: rect.height,
            scaleFactor: window.devicePixelRatio || 1,
          });
        }
      });
    };

    reportBounds();
    const ro = new ResizeObserver(reportBounds);
    ro.observe(el);
    if (settingsRef.current) ro.observe(settingsRef.current);
    window.addEventListener("resize", reportBounds);

    return () => {
      cancelAnimationFrame(rafId);
      ro.disconnect();
      window.removeEventListener("resize", reportBounds);
    };
  }, [
    onSyncViewport,
    railVisible,
    volumeOpen,
    settings.appShortcuts,
    showEditor,
    startingMirror,
    settingsOpen,
    moreAppsOpen,
    isMaximized,
    trueFullscreen,
  ]);

  const handleToggleMute = () => {
    const nextAudio = !settings.enableAudio;
    const nextSettings: Settings = {
      ...settings,
      enableAudio: nextAudio,
      volume: nextAudio && settings.volume === 0 ? 50 : settings.volume,
    };
    onUpdateSettings(nextSettings, nextAudio ? `Audio: ${nextSettings.volume}%` : "Muted");
  };

  if (trueFullscreen) return <div ref={viewportRef} className="h-full w-full bg-black" />;

  return (
    <div
      className="mirror-shell relative flex h-full w-full flex-col overflow-hidden text-[var(--zn-text)]"
    >
      {/* Slim Minimal Top Bar (draggable + double-click toggles Maximize/Restore) */}
      <header
        data-tauri-drag-region
        onDoubleClick={(e) => {
          if ((e.target as HTMLElement).closest("button")) return;
          onToggleMaximize();
        }}
        className="mirror-titlebar"
      >
        <div className="flex min-w-0 items-center gap-2 pointer-events-none">
          <BrandIcon size={16} />
          <span className="text-[12.5px] font-semibold tracking-[-0.015em] text-[var(--zn-text)]">
            PhoneMirror
          </span>
          <span className="h-[11px] w-px bg-white/15" />
          <span className="truncate text-[12px] text-[var(--zn-text-secondary)]">
            {deviceName}
          </span>
        </div>

        <div className="title-actions">
          <span role="status" className="mr-2 max-w-[30vw] truncate text-[11px] text-[var(--zn-text-secondary)]" title={toastText ?? ""}>
            {toastText}
          </span>
          <button title="Settings" aria-pressed={settingsOpen} onClick={onToggleSettings}>
            <GearIcon />
          </button>
          <button onClick={onMinimize} title="Minimize"><MinimizeIcon /></button>
          <button onClick={onToggleMaximize} title={isMaximized ? "Restore Down" : "Maximize"}>
            {isMaximized ? <RestoreIcon /> : <MaximizeIcon />}
          </button>
          <button onClick={onHideToTray} title="Hide to System Tray" className="title-close">
            <CloseIcon size={17} />
          </button>
          <button title={collapsed ? "Show sidebar" : "Hide sidebar"} aria-expanded={!collapsed}
            aria-controls="phone-rail" onClick={() => {
              if (!collapsed) onCloseMoreApps();
              setCollapsed((v) => !v);
            }}>
            {collapsed ? <ExpandLeftIcon /> : <CollapseRightIcon />}
          </button>
        </div>
      </header>

      {showEditor && device.kind === "connected" ? (
        <CropEditor key={device.serial} device={device} settings={settings}
          onCancel={() => setEditing(false)}
          onSave={(customCrop) => {
            setEditing(false);
            const enabled = customCrop.left !== 0 || customCrop.top !== 0 ||
              customCrop.right !== 10000 || customCrop.bottom !== 10000;
            onUpdateSettings({ ...settings, quickCrop: false, cropEnabled: enabled, customCrop: enabled ? customCrop : null },
              enabled ? "Crop saved" : "Full screen restored");
          }}
        />
      ) : (
        <div className="flex min-h-0 flex-1">
          <div className="relative flex min-w-0 flex-1 flex-col">
            <div ref={viewportRef} className="grid min-h-0 flex-1 place-items-center overflow-hidden text-xs text-[var(--zn-muted)]">
              {startingMirror && "Connecting phone screen…"}
            </div>
            {settings.appShortcuts && moreAppsOpen && (
              <MoreAppsPopover apps={installedApps} pinnedPackages={settings.pinnedPackages}
                onLaunch={onLaunchApp} onTogglePin={onTogglePinApp}
                onRefresh={onRefreshApps} onClose={onCloseMoreApps} />
            )}
          {settingsOpen && (
            <div className="settings-overlay" ref={settingsRef}>
            <SettingsDrawer settings={settings} onUpdate={onUpdateSettings}
              onEditCrop={() => setEditing(true)} onVolumeChange={onVolumeChange}
              onClose={onCloseSettings} onQuit={onQuit} />
            </div>
          )}
          </div>
          {railVisible && (
          <aside id="phone-rail" aria-label="Phone controls" className="phone-rail">
            <button className="rail-btn" onClick={onToggleTrueFullscreen} title="Full screen (F11)">
              <FullscreenIcon />
            </button>
            <div className="rail-volume" ref={volumeRef}>
              <button className="rail-btn" onClick={() => setVolumeOpen((v) => !v)}
                aria-expanded={volumeOpen} aria-label={`Volume ${effectiveVolume}%`}>
                <AudioIcon volume={effectiveVolume} />
              </button>
              {volumeOpen && (
                <div className="volume-control" role="group" aria-label="Sound controls" ref={popupRef}>
                  <button className="rail-btn" title={effectiveVolume ? "Mute" : "Unmute"} onClick={handleToggleMute}>
                    <AudioIcon volume={effectiveVolume} />
                  </button>
                  <input type="range" min="0" max="100" value={effectiveVolume} aria-label="Volume"
                    onChange={(e) => onVolumeChange(Number(e.target.value), false)}
                    onPointerUp={(e) => onVolumeChange(Number(e.currentTarget.value), true)}
                    onKeyUp={(e) => onVolumeChange(Number(e.currentTarget.value), true)}
                    style={{ background: `linear-gradient(to right, var(--zn-accent) ${effectiveVolume}%, var(--zn-active) 0)` }}
                    className="zn-slider" />
                  <span>{effectiveVolume}%</span>
                </div>
              )}
            </div>
            <div className="rail-tools zn-no-scrollbar">
              <button className="rail-btn" aria-pressed={settings.turnScreenOff}
                onClick={onTogglePanel}
                title={settings.turnScreenOff ? "Turn phone screen on" : "Turn phone screen off"}>
                <MoonIcon />
              </button>
              {settings.showCropButton && (
                <button className="rail-btn" aria-pressed={settings.quickCrop}
                  title={settings.quickCrop ? "Restore previous framing" : "Crop to 16:9"}
                  onClick={() => onUpdateSettings({ ...settings, quickCrop: !settings.quickCrop })}>
                  <CropIcon />
                </button>
              )}
              <button className="rail-btn stop-btn" onClick={onStopMirror} title="Stop mirroring">
                <PowerIcon />
              </button>
              {settings.appShortcuts && (
                <>
                  <div className="my-1 h-px w-5 shrink-0 bg-white/10" />
                  {pinnedApps.map((app) => (
                    <button className="rail-btn" key={app.packageName} onClick={() => onLaunchApp(app)}
                      title={app.label}>
                      <span className="grid size-[22px] place-items-center rounded-md text-[10px] font-bold text-white"
                        style={{ backgroundColor: app.accentColor }}>{app.initials}</span>
                    </button>
                  ))}
                  <button className="rail-btn" onClick={onToggleMoreApps} title="More apps" aria-pressed={moreAppsOpen}>
                    <MoreDotsIcon />
                  </button>
                </>
              )}
            </div>
            <nav aria-label="Android navigation">
              {(["Back", "Home", "Recent apps"] as const).map((action) => (
                <button className="rail-btn" key={action} aria-label={action} title={action}
                  onClick={() => onNavigate(action)}>
                  <svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor"
                    strokeWidth="1.8" strokeLinejoin="round" aria-hidden="true">
                    {action === "Back" ? <path d="M17 4.8Q17 3.6 15.9 4.2L4.6 11.3Q3.5 12 4.6 12.7L15.9 19.8Q17 20.4 17 19.2Z" />
                      : action === "Home" ? <circle cx="12" cy="12" r="8" />
                      : <rect x="5" y="5" width="14" height="14" rx="2.4" />}
                  </svg>
                </button>
              ))}
            </nav>
          </aside>
          )}
        </div>
      )}
    </div>
  );
}
