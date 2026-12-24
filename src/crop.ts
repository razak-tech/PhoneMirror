import type { CropRect } from "./types";

export const extent = 10000;
const clamp = (n: number, min: number, max: number) => Math.min(max, Math.max(min, n));

// Android ROTATION_90 places the natural top edge on the left of the display.
export function rotate(rect: CropRect, turns: number): CropRect {
  for (let i = 0; i < turns % 4; i++) {
    const { left, top, right, bottom } = rect;
    rect = { left: top, top: extent - right, right: bottom, bottom: extent - left };
  }
  return rect;
}

export function centered(width: number, height: number): CropRect {
  const ratio = width >= height ? 16 / 9 : 9 / 16;
  const left = Math.round(Math.max(0, 1 - ratio * height / width) * extent / 2);
  const top = Math.round(Math.max(0, 1 - width / (ratio * height)) * extent / 2);
  return { left, top, right: extent - left, bottom: extent - top };
}

export function adjust(rect: CropRect, handle: string, dx: number, dy: number, width: number, height: number) {
  let { left, top, right, bottom } = rect;
  const minW = Math.ceil(64 * extent / width);
  const minH = Math.ceil(64 * extent / height);
  if (handle === "move") {
    dx = clamp(dx, -left, extent - right);
    dy = clamp(dy, -top, extent - bottom);
    return { left: left + dx, top: top + dy, right: right + dx, bottom: bottom + dy };
  }
  if (handle.includes("w")) left = clamp(left + dx, 0, right - minW);
  if (handle.includes("e")) right = clamp(right + dx, left + minW, extent);
  if (handle.includes("n")) top = clamp(top + dy, 0, bottom - minH);
  if (handle.includes("s")) bottom = clamp(bottom + dy, top + minH, extent);
  return { left, top, right, bottom };
}
