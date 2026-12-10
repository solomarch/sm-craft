import { useEffect, useMemo, useRef, useState } from "react";
import { isActive, useApp } from "../store/app";
import { Icon } from "./Icon";

interface ActionItem {
  id: string;
  label: string;
  hint: string;
  run: () => void;
}

export function CommandPalette({ open, onClose }: { open: boolean; onClose: () => void }) {
  const [query, setQuery] = useState("");
  const [idx, setIdx] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  const instances = useApp((s) => s.instances);
  const states = useApp((s) => s.states);
  const setPage = useApp((s) => s.setPage);
  const openModal = useApp((s) => s.openModal);
  const launch = useApp((s) => s.launch);
  const kill = useApp((s) => s.kill);
  const toggleConsole = useApp((s) => s.toggleConsole);

  const actions = useMemo<ActionItem[]>(() => {
    const items: ActionItem[] = [
      { id: "nav-home", label: "Go to Home", hint: "Page", run: () => setPage("home") },
      { id: "nav-fps", label: "Go to FPS & Performance Lab", hint: "Page", run: () => setPage("fps") },
      { id: "nav-inst", label: "Go to Instances", hint: "Page", run: () => setPage("instances") },
      { id: "nav-srv", label: "Go to Servers", hint: "Page", run: () => setPage("servers") },
      { id: "nav-java", label: "Go to Java Runtimes", hint: "Page", run: () => setPage("java") },
      { id: "nav-set", label: "Go to Settings", hint: "Page", run: () => setPage("settings") },
      { id: "mod-new", label: "Create New Instance", hint: "Action", run: () => openModal("new") },
      { id: "mod-scan", label: "Scan PC for Launchers", hint: "Action", run: () => { setPage("instances"); openModal("scan"); } },
      { id: "con", label: "Toggle Live Console", hint: "View", run: () => toggleConsole() },
    ];
    for (const inst of instances) {
      const active = isActive(states, inst.id);
      items.push({
        id: `inst-${inst.id}`,
        label: active ? `Stop ${inst.name}` : `Launch ${inst.name}`,
        hint: `${inst.mcVersion} · ${inst.loader}`,
        run: () => {
          if (active) void kill(inst.id);
          else { void launch(inst.id); setPage("instances"); }
        },
      });
    }
    return items;
  }, [instances, states, setPage, openModal, launch, kill, toggleConsole]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return actions;
    return actions.filter((a) => a.label.toLowerCase().includes(q) || a.hint.toLowerCase().includes(q));
  }, [actions, query]);

  useEffect(() => {
    if (!open) return;
    setQuery("");
    setIdx(0);
    const id = setTimeout(() => inputRef.current?.focus(), 20);
    return () => clearTimeout(id);
  }, [open]);

  useEffect(() => {
    if (idx >= filtered.length) setIdx(Math.max(0, filtered.length - 1));
  }, [filtered.length, idx]);

  if (!open) return null;

  const exec = (item: ActionItem | undefined) => {
    if (!item) return;
    onClose();
    item.run();
  };

  return (
    <div className="cmd-backdrop" onClick={onClose}>
      <div className="cmd-palette" onClick={(e) => e.stopPropagation()} role="dialog" aria-label="Quick Commander">
        <div className="cmd-head">
          <Icon name="search" />
          <input
            ref={inputRef}
            type="text"
            placeholder="Quick Commander: jump, launch instance, or switch theme..."
            value={query}
            onChange={(e) => { setQuery(e.target.value); setIdx(0); }}
            onKeyDown={(e) => {
              if (e.key === "Escape") onClose();
              else if (e.key === "ArrowDown") { e.preventDefault(); setIdx((i) => Math.min(filtered.length - 1, i + 1)); }
              else if (e.key === "ArrowUp") { e.preventDefault(); setIdx((i) => Math.max(0, i - 1)); }
              else if (e.key === "Enter") { e.preventDefault(); exec(filtered[idx]); }
            }}
          />
          <kbd>ESC</kbd>
        </div>
        <div className="cmd-list">
          {filtered.length === 0 ? (
            <div className="cmd-empty">No matching commands</div>
          ) : (
            filtered.slice(0, 10).map((item, i) => (
              <button
                key={item.id}
                className={"cmd-row" + (i === idx ? " on" : "")}
                onMouseEnter={() => setIdx(i)}
                onClick={() => exec(item)}
              >
                <span>{item.label}</span>
                <small>{item.hint}</small>
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
