import type { AccentTheme, Settings } from "./types";

export const THEMES = [
  { key: "graphite", name: "Graphite", canvas: "#101012", panel: "#19191c", text: "#f3f3f5", accent: "orange" },
  { key: "midnight", name: "Midnight", canvas: "#0b1324", panel: "#16233c", text: "#eaf2ff", accent: "blue" },
  { key: "forest", name: "Forest", canvas: "#0c1916", panel: "#172d26", text: "#e1fff1", accent: "green" },
  { key: "plum", name: "Plum", canvas: "#190f20", panel: "#301c3a", text: "#f9eaff", accent: "pink" },
  { key: "mocha", name: "Mocha", canvas: "#1c1411", panel: "#32241d", text: "#fff1df", accent: "orange" },
] as const;

export function applyTheme(key: Settings["theme"], accent: AccentTheme) {
  const theme = THEMES.find(t => t.key === key) ?? THEMES[0];
  const style = document.documentElement.style;
  style.setProperty("--zn-canvas", theme.canvas);
  style.setProperty("--zn-panel", theme.panel);
  style.setProperty("--zn-text", theme.text);
  applyAccentTheme(accent);
}

export interface ThemePalette {
  key: AccentTheme;
  name: string;
  accent: string;
  soft: string;
  border: string;
  fg: string;
}

export const ACCENT_THEMES: ThemePalette[] = [
  {
    key: "orange",
    name: "Zinc Orange",
    accent: "#e86c2c",
    soft: "rgba(232, 108, 44, 0.16)",
    border: "rgba(232, 108, 44, 0.45)",
    fg: "#ffffff",
  },
  {
    key: "blue",
    name: "Zinc Blue",
    accent: "#3b82f6",
    soft: "rgba(59, 130, 246, 0.16)",
    border: "rgba(59, 130, 246, 0.45)",
    fg: "#ffffff",
  },
  {
    key: "violet",
    name: "Zinc Violet",
    accent: "#8b5cf6",
    soft: "rgba(139, 92, 246, 0.16)",
    border: "rgba(139, 92, 246, 0.45)",
    fg: "#ffffff",
  },
  {
    key: "pink",
    name: "Zinc Rose",
    accent: "#ec4899",
    soft: "rgba(236, 72, 153, 0.16)",
    border: "rgba(236, 72, 153, 0.45)",
    fg: "#ffffff",
  },
  {
    key: "green",
    name: "Zinc Green",
    accent: "#22c55e",
    soft: "rgba(34, 197, 94, 0.16)",
    border: "rgba(34, 197, 94, 0.45)",
    fg: "#041309",
  },
  {
    key: "teal",
    name: "Zinc Teal",
    accent: "#14b8a6",
    soft: "rgba(20, 184, 166, 0.16)",
    border: "rgba(20, 184, 166, 0.45)",
    fg: "#031512",
  },
];

export function getThemePalette(key: string): ThemePalette {
  return ACCENT_THEMES.find((t) => t.key === key) ?? ACCENT_THEMES[0];
}

export function applyAccentTheme(key: string): void {
  const palette = getThemePalette(key);
  const root = document.documentElement;
  root.style.setProperty("--zn-accent", palette.accent);
  root.style.setProperty("--zn-accent-soft", palette.soft);
  root.style.setProperty("--zn-accent-border", palette.border);
  root.style.setProperty("--zn-accent-fg", palette.fg);
}
