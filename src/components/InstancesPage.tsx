import { useMemo, useState } from "react";
import { api, errText } from "../lib/api";
import { formatPlayTime, initials, loaderLabel } from "../lib/format";
import { isActive, useApp } from "../store/app";
import { Icon } from "./Icon";
import { Console } from "./Console";
import { DetailsPanel } from "./DetailsPanel";
import { paletteFor, PixelScene } from "./PixelScene";

type ViewMode = "grid" | "list";
type SortMode = "recent" | "name" | "playtime";

function readInitialView(): ViewMode {
  try {
    return localStorage.getItem("smcraft.instancesView") === "list" ? "list" : "grid";
  } catch {
    return "grid";
  }
}

function fmtRam(mb: number): string {
  return mb >= 1024 ? `${(mb / 1024).toFixed(mb % 1024 === 0 ? 0 : 1)} GB` : `${mb} MB`;
}

export function InstancesPage() {
  const instances = useApp((s) => s.instances);
  const settings = useApp((s) => s.settings);
  const group = useApp((s) => s.group);
  const setGroup = useApp((s) => s.setGroup);
  const search = useApp((s) => s.search);
  const setSearch = useApp((s) => s.setSearch);
  const selectedId = useApp((s) => s.selectedId);
  const select = useApp((s) => s.select);
  const states = useApp((s) => s.states);
  const launch = useApp((s) => s.launch);
  const kill = useApp((s) => s.kill);
  const openModal = useApp((s) => s.openModal);
  const consoleOpen = useApp((s) => s.consoleOpen);
  const toast = useApp((s) => s.toast);

  const [view, setView] = useState<ViewMode>(readInitialView);
  const [sort, setSort] = useState<SortMode>("recent");

  const switchView = (mode: ViewMode) => {
    setView(mode);
    try {
      localStorage.setItem("smcraft.instancesView", mode);
    } catch {
      /* ignore */
    }
  };

  const groups = useMemo(() => {
    const names = ["All", ...settings.groups];
    for (const i of instances) if (i.group && !names.includes(i.group)) names.push(i.group);
    return names;
  }, [settings.groups, instances]);

  const shown = useMemo(() => {
    const q = search.trim().toLowerCase();
    const filtered = instances.filter(
      (i) =>
        (group === "All" || i.group === group) &&
        (q === "" ||
          i.name.toLowerCase().includes(q) ||
          i.mcVersion.toLowerCase().includes(q) ||
          i.loader.toLowerCase().includes(q)),
    );
    return [...filtered].sort((a, b) => {
      if (sort === "name") return a.name.localeCompare(b.name);
      if (sort === "playtime") return b.playTimeSecs - a.playTimeSecs;
      return (b.lastPlayed ?? 0) - (a.lastPlayed ?? 0);
    });
  }, [instances, group, search, sort]);

  const runningCount = useMemo(
    () => instances.filter((i) => isActive(states, i.id)).length,
    [instances, states],
  );

  const count = (g: string) => (g === "All" ? instances.length : instances.filter((i) => i.group === g).length);

  const openSubAction = (e: React.MouseEvent, id: string, modal: "mods" | "edit") => {
    e.stopPropagation();
    select(id);
    openModal(modal);
  };

  const openFolder = (e: React.MouseEvent, id: string) => {
    e.stopPropagation();
    select(id);
    api.openInstanceFolder(id).catch((err) => toast(errText(err), "error"));
  };

  return (
    <>
      <div className="center">
        <div className="toolbar">
          <div className="instance-heading">
            <span>Library</span>
            <h2>{group === "All" ? "Instances" : group}</h2>
            <small>
              {shown.length} {shown.length === 1 ? "instance" : "instances"}
              {runningCount > 0 ? ` · ${runningCount} running` : ""}
              {shown.length > 0 ? " · double-click to launch" : ""}
            </small>
          </div>
          <input
            className="search"
            type="text"
            placeholder="Search name, version, or loader…"
            aria-label="Search instances by name, version, or loader"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
          <select
            className="inst-sort"
            value={sort}
            onChange={(e) => setSort(e.target.value as SortMode)}
            aria-label="Sort instances"
          >
            <option value="recent">Recently played</option>
            <option value="playtime">Most playtime</option>
            <option value="name">Name (A–Z)</option>
          </select>
          <div className="view-switch" role="group" aria-label="View layout">
            <button
              className={"view-btn" + (view === "grid" ? " on" : "")}
              onClick={() => switchView("grid")}
              title="Card grid view"
              aria-label="Card grid view"
            >
              <Icon name="grid" />
            </button>
            <button
              className={"view-btn" + (view === "list" ? " on" : "")}
              onClick={() => switchView("list")}
              title="List view"
              aria-label="List view"
            >
              <svg className="ic" viewBox="0 0 24 24" aria-hidden="true">
                <path d="M4 6h16M4 12h16M4 18h16" />
              </svg>
            </button>
          </div>
          <button className="btn" onClick={() => openModal("scan")}>
            <Icon name="refresh" /> Scan PC
          </button>
          <button className="btn primary" onClick={() => openModal("new")}>
            <Icon name="plus" /> New instance
          </button>
        </div>

        <div className="group-bar" role="tablist" aria-label="Instance groups">
          {groups.map((g) => (
            <button
              key={g}
              role="tab"
              aria-selected={group === g}
              className={"gchip" + (group === g ? " on" : "")}
              onClick={() => setGroup(g)}
            >
              <span>{g}</span>
              <span className="gcount">{count(g)}</span>
            </button>
          ))}
        </div>

        {shown.length === 0 ? (
          <div className="empty">
            <h3>{instances.length === 0 ? "Start your first instance" : "No instances match"}</h3>
            {instances.length === 0
              ? "Pick a Minecraft version and SM Craft sets up the rest."
              : "Try another group or clear your search filter."}
            {instances.length === 0 && (
              <div style={{ marginTop: 10 }}>
                <button className="btn primary" onClick={() => openModal("new")}>
                  <Icon name="plus" /> Add instance
                </button>
              </div>
            )}
            {instances.length > 0 && (search || group !== "All") && (
              <div style={{ marginTop: 10 }}>
                <button className="btn" onClick={() => { setGroup("All"); setSearch(""); }}>
                  Clear filters
                </button>
              </div>
            )}
          </div>
        ) : view === "grid" ? (
          <div className="grid inst-grid">
            {shown.map((i) => {
              const active = isActive(states, i.id);
              const selected = selectedId === i.id;
              return (
                <div
                  key={i.id}
                  role="button"
                  tabIndex={0}
                  className={"tile inst-card" + (selected ? " sel" : "") + (active ? " running" : "")}
                  onClick={() => select(i.id)}
                  onDoubleClick={() => launch(i.id)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      select(i.id);
                    }
                  }}
                  title="Click to inspect · Double-click to launch"
                >
                  {active && (
                    <span className="inst-live-pill">
                      <span className="dot" /> Running
                    </span>
                  )}
                  <div className="tile-art">
                    <PixelScene palette={paletteFor(i.id)} seed={i.id.length * 7 + 3} w={280} h={76} clouds={3} />
                    {i.group && <span className="tile-group">{i.group}</span>}
                  </div>
                  <div className="tile-content">
                    <div className="ico" style={{ background: i.icon }}>
                      {initials(i.name)}
                    </div>
                    <div className="tile-copy">
                      <div className="nm">{i.name}</div>
                      <div className="sub">
                        {loaderLabel(i)} · <span className="inst-ram">{fmtRam(i.maxRamMb)}</span>
                      </div>
                    </div>
                  </div>
                  <div className="tile-foot">
                    <span className="tile-playtime">{formatPlayTime(i.playTimeSecs)}</span>
                    <div className="tile-quick">
                      <button
                        className="btn ghost icon-only"
                        onClick={(e) => openSubAction(e, i.id, "mods")}
                        title="Manage mods"
                        aria-label={`Manage mods for ${i.name}`}
                      >
                        <Icon name="puzzle" />
                      </button>
                      <button
                        className="btn ghost icon-only"
                        onClick={(e) => openSubAction(e, i.id, "edit")}
                        title="Edit instance"
                        aria-label={`Edit ${i.name}`}
                      >
                        <Icon name="edit" />
                      </button>
                      <button
                        className="btn ghost icon-only"
                        onClick={(e) => openFolder(e, i.id)}
                        title="Open folder"
                        aria-label={`Open folder for ${i.name}`}
                      >
                        <Icon name="folder" />
                      </button>
                      <button
                        className={"btn tile-launch " + (active ? "danger" : "primary")}
                        onClick={(e) => {
                          e.stopPropagation();
                          select(i.id);
                          if (active) void kill(i.id);
                          else void launch(i.id);
                        }}
                      >
                        <Icon name={active ? "stop" : "play"} />
                        {active ? "Stop" : "Play"}
                      </button>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        ) : (
          <div className="inst-list">
            {shown.map((i) => {
              const active = isActive(states, i.id);
              const selected = selectedId === i.id;
              return (
                <div
                  key={i.id}
                  role="button"
                  tabIndex={0}
                  className={"inst-row" + (selected ? " sel" : "") + (active ? " running" : "")}
                  onClick={() => select(i.id)}
                  onDoubleClick={() => launch(i.id)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      select(i.id);
                    }
                  }}
                  title="Click to inspect · Double-click to launch"
                >
                  <div className="ico" style={{ background: i.icon }}>
                    {initials(i.name)}
                    {active && <span className="dot" />}
                  </div>
                  <div className="inst-row-main">
                    <div className="nm">{i.name}</div>
                    <div className="sub">
                      {loaderLabel(i)} · {fmtRam(i.maxRamMb)} RAM
                    </div>
                  </div>
                  {i.group && <span className="badge">{i.group}</span>}
                  <span className="inst-row-time">{formatPlayTime(i.playTimeSecs)}</span>
                  <div className="inst-row-actions">
                    <button
                      className="btn ghost icon-only"
                      onClick={(e) => openSubAction(e, i.id, "mods")}
                      title="Manage mods"
                      aria-label={`Manage mods for ${i.name}`}
                    >
                      <Icon name="puzzle" />
                    </button>
                    <button
                      className="btn ghost icon-only"
                      onClick={(e) => openSubAction(e, i.id, "edit")}
                      title="Edit instance"
                      aria-label={`Edit ${i.name}`}
                    >
                      <Icon name="edit" />
                    </button>
                    <button
                      className="btn ghost icon-only"
                      onClick={(e) => openFolder(e, i.id)}
                      title="Open folder"
                      aria-label={`Open folder for ${i.name}`}
                    >
                      <Icon name="folder" />
                    </button>
                    <button
                      className={"btn " + (active ? "danger" : "primary")}
                      onClick={(e) => {
                        e.stopPropagation();
                        select(i.id);
                        if (active) void kill(i.id);
                        else void launch(i.id);
                      }}
                    >
                      <Icon name={active ? "stop" : "play"} />
                      {active ? "Stop" : "Launch"}
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
        {consoleOpen && selectedId && <Console instanceId={selectedId} />}
      </div>
      <DetailsPanel />
    </>
  );
}
