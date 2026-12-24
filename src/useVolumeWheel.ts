import { useEffect, useRef } from "react";
import type { Settings } from "./types";

export function useVolumeWheel(
  settings: Settings,
  onVolumeChange: (level: number, persist: boolean) => void,
) {
  const ref = useRef<HTMLDivElement>(null);
  const latest = useRef(0);
  latest.current = settings.enableAudio ? settings.volume : 0;

  useEffect(() => {
    const control = ref.current;
    if (!control) return;
    const wheel = (event: WheelEvent) => {
      if (!event.deltaY || event.ctrlKey) return;
      event.preventDefault();
      event.stopPropagation();
      // WebView2 reports a negative deltaY when rolling the wheel up.
      const up = event.deltaY < 0;
      const increment = up !== settings.reverseVolumeWheel;
      const level = Math.max(0, Math.min(100, latest.current + (increment ? 5 : -5)));
      if (level !== latest.current) {
        latest.current = level;
        onVolumeChange(level, false);
      }
    };
    control.addEventListener("wheel", wheel, { passive: false });
    return () => control.removeEventListener("wheel", wheel);
  });

  return ref;
}
