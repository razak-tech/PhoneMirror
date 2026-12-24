import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useCallback, useEffect, useRef, useState } from "react";
import { CompactWindow } from "./components/CompactWindow";
import { ConnectedShell } from "./components/ConnectedShell";
import { applyTheme } from "./themes";
import {
  DEFAULT_SETTINGS,
  type AppSnapshot,
  type PhoneApp,
  type Settings,
  type ViewportRect,
} from "./types";

const INITIAL_SNAPSHOT: AppSnapshot = {
  device: { kind: "disconnected" },
  mirroring: false,
  startingMirror: false,
  activeCrop: null,
  installedApps: [],
  settings: DEFAULT_SETTINGS,
  lastError: null,
  isMaximized: false,
  trueFullscreen: false,
};

export default function App() {
  const [snapshot, setSnapshot] = useState<AppSnapshot>(INITIAL_SNAPSHOT);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [moreAppsOpen, setMoreAppsOpen] = useState(false);
  const [toastText, setToastText] = useState<string | null>(null);
  const toastTimer = useRef<number | null>(null);
  const volumePersistTimer = useRef<number | null>(null);

  const showToast = useCallback((msg: string) => {
    setToastText(msg);
    if (toastTimer.current !== null) {
      window.clearTimeout(toastTimer.current);
    }
    toastTimer.current = window.setTimeout(() => {
      setToastText(null);
    }, 2000);
  }, []);

  useEffect(() => {
    applyTheme(snapshot.settings.theme, snapshot.settings.accentTheme);
  }, [snapshot.settings.theme, snapshot.settings.accentTheme]);

  useEffect(() => {
    let mounted = true;
    const unlisteners: Array<() => void> = [];

    invoke<AppSnapshot>("get_state")
      .then((initial) => {
        if (mounted) setSnapshot(initial);
      })
      .catch(() => {});

    listen<AppSnapshot>("state-changed", (event) => {
      if (!mounted) return;
      setSnapshot(event.payload);
      if (!event.payload.mirroring && !event.payload.startingMirror) {
        setMoreAppsOpen(false);
      }
      if (event.payload.trueFullscreen) {
        setSettingsOpen(false);
        setMoreAppsOpen(false);
      }
    }).then((unlisten) => unlisteners.push(unlisten));

    listen<string>("toast", (event) => {
      if (mounted && event.payload) showToast(event.payload);
    }).then((unlisten) => unlisteners.push(unlisten));

    listen("open-settings", () => {
      if (!mounted) return;
      setMoreAppsOpen(false);
      setSettingsOpen(true);
    }).then((unlisten) => unlisteners.push(unlisten));

    listen("phone-detected", () => {
      if (!mounted) return;
      setMoreAppsOpen(false);
      setSettingsOpen(false);
    }).then((unlisten) => unlisteners.push(unlisten));

    return () => {
      mounted = false;
      for (const un of unlisteners) un();
      if (toastTimer.current !== null) {
        window.clearTimeout(toastTimer.current);
      }
      if (volumePersistTimer.current !== null) {
        window.clearTimeout(volumePersistTimer.current);
      }
    };
  }, [showToast]);

  const volumeQueue = useRef(Promise.resolve());
  const handleUpdateSettings = useCallback(
    (next: Settings, toast?: string) => {
      if (volumePersistTimer.current !== null) {
        window.clearTimeout(volumePersistTimer.current);
        volumePersistTimer.current = null;
      }
      if (!next.appShortcuts) {
        setMoreAppsOpen(false);
      }
      setSnapshot((prev) => ({ ...prev, settings: next }));
      if (toast) showToast(toast);
      invoke<AppSnapshot>("update_settings", { patch: next })
        .then((updated) => setSnapshot(updated))
        .catch((err) => {
          showToast(String(err));
          invoke<AppSnapshot>("get_state").then(setSnapshot).catch(() => {});
        });
    },
    [showToast],
  );

  const handleVolumeChange = useCallback((volume: number, persist: boolean) => {
    const clamped = Math.max(0, Math.min(100, Math.round(volume)));
    if (volumePersistTimer.current !== null) {
      window.clearTimeout(volumePersistTimer.current);
      volumePersistTimer.current = null;
    }
    setSnapshot((prev) => ({
      ...prev,
      settings: {
        ...prev.settings,
        volume: clamped,
        enableAudio: clamped > 0,
      },
    }));
    const send = (save: boolean, volume?: number) => {
      volumeQueue.current = volumeQueue.current
        .then(() => invoke<void>("set_volume", { volume, persist: save }))
        .catch((err) => showToast(String(err)));
    };
    send(persist, clamped);
    if (!persist) {
      volumePersistTimer.current = window.setTimeout(() => {
        volumePersistTimer.current = null;
        send(true);
      }, 250);
    }
  }, [showToast]);

  const handleToggleMaximize = useCallback(() => {
    invoke<AppSnapshot>("toggle_maximize")
      .then((updated) => setSnapshot(updated))
      .catch(() => {});
  }, []);

  const handleToggleTrueFullscreen = useCallback(() => {
    setSettingsOpen(false);
    setMoreAppsOpen(false);
    invoke<AppSnapshot>("toggle_true_fullscreen")
      .then((updated) => setSnapshot(updated))
      .catch(() => {});
  }, []);

  const handleStartMirror = useCallback(() => {
    setSettingsOpen(false);
    invoke<AppSnapshot>("start_mirror")
      .then((updated) => setSnapshot(updated))
      .catch((err) => showToast(String(err)));
  }, [showToast]);

  const handleStopMirror = useCallback(() => {
    setSettingsOpen(false);
    setMoreAppsOpen(false);
    invoke<AppSnapshot>("stop_mirror")
      .then((updated) => setSnapshot(updated))
      .catch(() => {});
  }, []);

  const handleLaunchApp = useCallback(
    (app: PhoneApp) => {
      setMoreAppsOpen(false);
      showToast(`Launching ${app.label}`);
      invoke("launch_phone_app", { packageName: app.packageName }).catch((err) =>
        showToast(String(err)),
      );
    },
    [showToast],
  );

  const handleTogglePinApp = useCallback(
    (packageName: string) => {
      const current = snapshot.settings.pinnedPackages;
      const isPinned = current.includes(packageName);
      const pinnedPackages = isPinned
        ? current.filter((p) => p !== packageName)
        : [...current, packageName];
      handleUpdateSettings(
        { ...snapshot.settings, pinnedPackages },
        isPinned ? "Unpinned from dock" : "Pinned to dock",
      );
    },
    [snapshot.settings, handleUpdateSettings],
  );

  const handleRefreshApps = useCallback(() => {
    showToast("Refreshing apps");
    invoke("refresh_phone_apps").catch((err) => showToast(String(err)));
  }, [showToast]);

  const handleSyncViewport = useCallback((rect: ViewportRect) => {
    invoke("sync_viewport", { rect }).catch(() => {});
  }, []);

  const handleMinimize = useCallback(() => {
    getCurrentWindow()
      .minimize()
      .catch(() => {});
  }, []);

  const handleHideToTray = useCallback(() => {
    setSettingsOpen(false);
    setMoreAppsOpen(false);
    invoke("hide_to_tray").catch(() => {});
  }, []);

  const handleQuit = useCallback(() => {
    invoke("quit_app").catch(() => {});
  }, []);

  const prompt = getCurrentWindow().label === "prompt";
  const showConnectedShell = !prompt &&
    snapshot.device.kind === "connected" && (snapshot.mirroring || snapshot.startingMirror);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (e.defaultPrevented || e.isComposing) return;
      if (target && (target.tagName === "INPUT" || target.tagName === "SELECT" || target.tagName === "TEXTAREA")) {
        if (e.key === "Escape") {
          setMoreAppsOpen(false);
        }
        return;
      }

      if (e.key === "Escape") {
        if (snapshot.trueFullscreen) {
          e.preventDefault();
          invoke<AppSnapshot>("set_true_fullscreen", { enabled: false })
            .then((updated) => setSnapshot(updated))
            .catch(() => {});
        } else if (moreAppsOpen) {
          setMoreAppsOpen(false);
        } else if (settingsOpen) {
          setSettingsOpen(false);
        } else if (!showConnectedShell && snapshot.device.kind === "connected") {
          e.preventDefault();
          handleHideToTray();
        }
        return;
      }

      if (e.altKey || e.metaKey || target?.isContentEditable) return;
      if (!showConnectedShell || e.shiftKey) return;

      const action = e.ctrlKey
        ? { ArrowUp: "volumeUp", ArrowDown: "volumeDown", KeyM: "toggleMute" }[e.code]
        : e.code === "Backspace" ? "back" : undefined;
      if (action) {
        e.preventDefault();
        if (!e.repeat || action === "volumeUp" || action === "volumeDown") {
          volumeQueue.current = volumeQueue.current
            .then(() => invoke<void>("mirror_shortcut", { action }))
            .catch((err) => showToast(String(err)));
        }
        return;
      }

      const lower = e.key.toLowerCase();
      if (!e.ctrlKey && lower === "f") {
        e.preventDefault();
        handleToggleTrueFullscreen();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    showConnectedShell,
    snapshot.device.kind,
    snapshot.trueFullscreen,
    moreAppsOpen,
    settingsOpen,
    handleHideToTray,
    handleToggleTrueFullscreen,
    showToast,
  ]);

  if (showConnectedShell) {
    return (
      <ConnectedShell
        snapshot={snapshot}
        settingsOpen={settingsOpen}
        moreAppsOpen={moreAppsOpen}
        toastText={toastText}
        onToggleSettings={() => {
          setMoreAppsOpen(false);
          setSettingsOpen((v) => !v);
        }}
        onCloseSettings={() => setSettingsOpen(false)}
        onToggleMoreApps={() => {
          setSettingsOpen(false);
          setMoreAppsOpen((v) => !v);
        }}
        onCloseMoreApps={() => setMoreAppsOpen(false)}
        onUpdateSettings={handleUpdateSettings}
        onVolumeChange={handleVolumeChange}
        onToggleMaximize={handleToggleMaximize}
        onToggleTrueFullscreen={handleToggleTrueFullscreen}
        onTogglePanel={() => {
          invoke<AppSnapshot>("toggle_phone_panel").then(setSnapshot).catch(err => showToast(String(err)));
        }}
        onNavigate={(action) => {
          invoke("navigate_phone", { action }).catch((err) => showToast(String(err)));
        }}
        onLaunchApp={handleLaunchApp}
        onTogglePinApp={handleTogglePinApp}
        onRefreshApps={handleRefreshApps}
        onSyncViewport={handleSyncViewport}
        onStopMirror={handleStopMirror}
        onMinimize={handleMinimize}
        onHideToTray={handleHideToTray}
        onQuit={handleQuit}
      />
    );
  }

  if (!prompt) return null;
  return (
    <CompactWindow
      snapshot={snapshot}
      settingsOpen={settingsOpen}
      onToggleSettings={setSettingsOpen}
      onStartMirror={handleStartMirror}
      onUpdateSettings={handleUpdateSettings}
      onVolumeChange={handleVolumeChange}
      onHideToTray={handleHideToTray}
      onQuit={handleQuit}
    />
  );
}
