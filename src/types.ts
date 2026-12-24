export type AccentTheme = "orange" | "blue" | "violet" | "pink" | "green" | "teal";

export interface CropRect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface Settings {
  theme: "graphite" | "midnight" | "forest" | "plum" | "mocha";
  showCropButton: boolean;
  quickCrop: boolean;
  cropEnabled: boolean;
  customCrop: CropRect | null;
  accentTheme: AccentTheme;
  appShortcuts: boolean;
  pinnedPackages: string[];
  startMaximized: boolean;
  turnScreenOff: boolean;
  stayAwake: boolean;
  enableAudio: boolean;
  volume: number;
  reverseVolumeWheel: boolean;
  videoMbps: 8 | 24 | 40;
  autoMirrorOnConnect: boolean;
  startWithWindows: boolean;
}

export type DeviceConnectionState =
  | { kind: "disconnected" }
  | { kind: "unauthorized"; serial: string }
  | { kind: "connected"; serial: string; name: string; width: number; height: number };

export interface PhoneApp {
  packageName: string;
  label: string;
  accentColor: string;
  initials: string;
  component?: string;
}

export interface ViewportRect {
  x: number;
  y: number;
  width: number;
  height: number;
  scaleFactor: number;
  overlayBounds?: [number, number, number, number];
}

export interface AppSnapshot {
  device: DeviceConnectionState;
  mirroring: boolean;
  startingMirror: boolean;
  activeCrop: string | null;
  installedApps: PhoneApp[];
  settings: Settings;
  lastError: string | null;
  isMaximized: boolean;
  trueFullscreen: boolean;
}

export const DEFAULT_SETTINGS: Settings = {
  theme: "graphite",
  showCropButton: false,
  quickCrop: false,
  cropEnabled: false,
  customCrop: null,
  accentTheme: "orange",
  appShortcuts: false,
  pinnedPackages: [],
  startMaximized: false,
  turnScreenOff: false,
  stayAwake: true,
  enableAudio: true,
  volume: 100,
  reverseVolumeWheel: false,
  videoMbps: 24,
  autoMirrorOnConnect: false,
  startWithWindows: false,
};
