import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState, type PointerEvent } from "react";
import { adjust, centered, extent, rotate } from "../crop";
import type { CropRect, DeviceConnectionState, Settings } from "../types";

interface Props {
  device: Extract<DeviceConnectionState, { kind: "connected" }>;
  settings: Settings;
  onSave: (crop: CropRect) => void;
  onCancel: () => void;
}

const handles = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];

export function CropEditor({ device, settings, onSave, onCancel }: Props) {
  const [preview, setPreview] = useState<{ url: string; rotation: number }>();
  const [error, setError] = useState("");
  const [revision, refresh] = useState(0);
  const [crop, setCrop] = useState(() => settings.customCrop ?? centered(device.width, device.height));
  const drag = useRef<{ handle: string; x: number; y: number; start: CropRect } | null>(null);

  useEffect(() => {
    void invoke("set_crop_editor", { open: true });
    return () => { void invoke("set_crop_editor", { open: false }); };
  }, []);

  useEffect(() => {
    let disposed = false;
    let url = "";
    setError("");
    setPreview(undefined);
    invoke<ArrayBuffer>("capture_crop_preview").then(async (buffer) => {
      if (disposed) return;
      const rotation = new Uint8Array(buffer)[0];
      url = URL.createObjectURL(new Blob([buffer.slice(1)], { type: "image/png" }));
      const image = new Image();
      image.src = url;
      await image.decode();
      if (disposed) return;
      const expectedPortrait = rotation % 2 ? device.width > device.height : device.height > device.width;
      if ((image.height > image.width) !== expectedPortrait) {
        throw new Error("Screen rotated. Refresh the preview.");
      }
      setPreview({ url, rotation });
    }).catch((err) => { if (!disposed) setError(String(err)); });
    return () => {
      disposed = true;
      if (url) URL.revokeObjectURL(url);
    };
  }, [device.width, device.height, revision]);

  const rotation = preview?.rotation ?? 0;
  const width = rotation % 2 ? device.height : device.width;
  const height = rotation % 2 ? device.width : device.height;
  const rect = rotate(crop, rotation);
  const w = rect.right - rect.left;
  const h = rect.bottom - rect.top;
  const pixels = (v: number, size: number) => Math.round(v * size / extent) & ~1;
  const sizeX = pixels(rect.right, width) - pixels(rect.left, width);
  const sizeY = pixels(rect.bottom, height) - pixels(rect.top, height);

  const pointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || !e.isPrimary) return;
    const handle = (e.target as HTMLElement).dataset.handle;
    if (!handle) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { handle, x: e.clientX, y: e.clientY, start: rect };
  };
  const pointerMove = (e: PointerEvent<HTMLDivElement>) => {
    if (!drag.current || !e.currentTarget.hasPointerCapture(e.pointerId)) return;
    const { handle, start, x, y } = drag.current;
    const bounds = e.currentTarget.getBoundingClientRect();
    const next = adjust(start, handle, Math.round((e.clientX - x) * extent / bounds.width),
      Math.round((e.clientY - y) * extent / bounds.height), width, height);
    setCrop(rotate(next, 4 - rotation));
  };

  return (
    <section className="flex min-h-0 flex-1 flex-col gap-3 p-3 text-xs" aria-label="Crop editor">
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="mr-auto font-semibold">Crop screen</h2>
        <span className="tabular-nums text-[var(--zn-text-secondary)]">{sizeX} × {sizeY}</span>
        <button className="crop-btn" onClick={() => refresh(v => v + 1)}>Refresh</button>
        <button className="crop-btn" onClick={() => setCrop(centered(device.width, device.height))}>16:9</button>
        <button className="crop-btn" onClick={() => setCrop({ left: 0, top: 0, right: extent, bottom: extent })}>Reset</button>
      </div>
      <div className="mx-3 my-2 grid min-h-0 flex-1 place-items-center [container-type:size]">
        {preview ? (
          <div className="relative touch-none" style={{ width: `min(100cqw, ${100 * width / height}cqh)`, aspectRatio: width / height }}
            onPointerDown={pointerDown} onPointerMove={pointerMove} onLostPointerCapture={() => { drag.current = null; }}>
            <div className="absolute inset-0 overflow-hidden">
              <img src={preview.url} alt="Current phone screen" draggable={false} className="size-full" />
              <div className="crop-grid" style={{ left: rect.left / 100 + "%", top: rect.top / 100 + "%",
                width: w / 100 + "%", height: h / 100 + "%" }} />
            </div>
            <div data-handle="move" className="absolute cursor-move" style={{ left: rect.left / 100 + "%",
              top: rect.top / 100 + "%", width: w / 100 + "%", height: h / 100 + "%" }}>
              {handles.map((handle) => (
                <span key={handle} className="crop-handle" data-handle={handle} style={{
                  left: handle.includes("w") ? 0 : handle.includes("e") ? "100%" : "50%",
                  top: handle.includes("n") ? 0 : handle.includes("s") ? "100%" : "50%",
                  cursor: handle + "-resize",
                }} />
              ))}
            </div>
          </div>
        ) : <p className="text-center">{error || "Capturing current screen…"}</p>}
      </div>
      <footer className="flex flex-wrap items-center justify-end gap-2">
        <span className="mr-auto text-[var(--zn-text-secondary)]">Drag the frame or its handles to adjust.</span>
        <button className="crop-btn" onClick={onCancel}>Cancel</button>
        <button className="crop-btn primary" disabled={!preview || sizeX < 64 || sizeY < 64}
          onClick={() => onSave(crop)}>{w === extent && h === extent ? "Save full screen" : "Save crop"}</button>
      </footer>
    </section>
  );
}
