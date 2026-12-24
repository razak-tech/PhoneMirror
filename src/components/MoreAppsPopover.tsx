import { useMemo, useState } from "react";
import type { PhoneApp } from "../types";
import { CloseIcon, RefreshIcon } from "./Icons";

interface MoreAppsPopoverProps {
  apps: PhoneApp[];
  pinnedPackages: string[];
  onLaunch: (app: PhoneApp) => void;
  onTogglePin: (packageName: string) => void;
  onRefresh: () => void;
  onClose: () => void;
}

export function MoreAppsPopover({
  apps,
  pinnedPackages,
  onLaunch,
  onTogglePin,
  onRefresh,
  onClose,
}: MoreAppsPopoverProps) {
  const [query, setQuery] = useState("");

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return apps;
    return apps.filter(
      (a) =>
        a.label.toLowerCase().includes(q) || a.packageName.toLowerCase().includes(q),
    );
  }, [apps, query]);

  return (
    <section
      aria-label="More Apps"
      className="flex max-h-[min(220px,65%)] shrink-0 flex-col gap-2.5 rounded-[16px] border border-[var(--zn-border)] bg-[var(--zn-panel)] p-3.5 shadow-[var(--zn-shadow)]"
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <span className="text-[13px] font-semibold tracking-[-0.015em] text-[var(--zn-text)]">
            More Apps
          </span>
          <span className="text-[11px] text-[var(--zn-muted)]">{filtered.length}</span>
        </div>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={onRefresh}
            title="Refresh installed phone apps"
            className="inline-flex h-6 w-6 cursor-pointer items-center justify-center rounded-[7px] bg-[var(--zn-panel-elevated)] text-[var(--zn-text-secondary)] transition-colors hover:bg-[var(--zn-active)] hover:text-[var(--zn-text)]"
          >
            <RefreshIcon />
          </button>
          <button
            type="button"
            onClick={onClose}
            title="Close"
            className="inline-flex h-6 w-6 cursor-pointer items-center justify-center rounded-[7px] bg-[var(--zn-panel-elevated)] text-[var(--zn-text-secondary)] transition-colors hover:bg-[var(--zn-active)] hover:text-[var(--zn-text)]"
          >
            <CloseIcon size={10} />
          </button>
        </div>
      </div>

      <input
        type="text"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder="Search phone apps (right-click to pin or unpin)..."
        className="w-full rounded-[9px] border border-[var(--zn-border)] bg-[var(--zn-canvas)] px-3 py-1.5 text-[11.5px] text-[var(--zn-text)] placeholder:text-[var(--zn-muted)] outline-none focus:border-[var(--zn-border-strong)]"
      />

      <div className="grid grid-cols-[repeat(auto-fill,minmax(92px,1fr))] gap-1 overflow-y-auto pr-1 zn-scroll">
        {filtered.map((app) => {
          const isPinned = pinnedPackages.includes(app.packageName);
          return (
            <button
              key={app.packageName}
              type="button"
              onClick={() => onLaunch(app)}
              onContextMenu={(e) => {
                e.preventDefault();
                onTogglePin(app.packageName);
              }}
              title={`${app.label} (${app.packageName}) - Left-click to launch, right-click to ${
                isPinned ? "unpin from dock" : "pin to dock"
              }`}
              className="relative flex cursor-pointer flex-col items-center gap-1.5 rounded-[10px] px-1 py-2 text-[10.5px] text-[var(--zn-text)] transition-colors hover:bg-[var(--zn-active)]"
            >
              {isPinned && (
                <span
                  aria-label="Pinned"
                  className="absolute top-1.5 right-1.5 h-1.5 w-1.5 rounded-full bg-[var(--zn-accent)]"
                />
              )}
              <span
                className="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-[7px] text-[10px] font-bold text-white"
                style={{ backgroundColor: app.accentColor }}
              >
                {app.initials}
              </span>
              <span className="w-full truncate text-center text-[10.5px] leading-tight">
                {app.label}
              </span>
            </button>
          );
        })}
        {filtered.length === 0 && (
          <div className="col-span-full py-4 text-center text-xs text-[var(--zn-muted)]">
            No matching apps found
          </div>
        )}
      </div>
    </section>
  );
}
