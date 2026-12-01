import { useMemo, useState } from "react";
import { formatPlayTime, initials, loaderLabel } from "../lib/format";
import { isActive, useApp } from "../store/app";
import { Icon } from "./Icon";
import { Console } from "./Console";
import { DetailsPanel } from "./DetailsPanel";
import { paletteFor, PixelScene } from "./PixelScene";

type ViewMode = "grid" | "list";

function readInitialView(): ViewMode {
  try {
    return localStorage.getItem("smcraft.instancesView") === "list" ? "list" : "grid";
  } catch {
    return "grid";
  }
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

  const [view, setView] = useState<ViewMode>(readInitialView);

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
    return instances.filter(
      (i) =>
        (group === "All" || i.group === group) &&
        (q === "" || i.name.toLowerCase().includes(q) || i.mcVersion.toLowerCase().includes(q)),
    );
  }, [instances, group, search]);

  const count = (g: string) => (g === "All" ? instances.length : instances.filter((i) => i.group === g).length);

  return (
    <>
      <div className="center">
        <div className="toolbar">
          <div className="instance-heading">
            <span>Library</span>
            <h2>{group === "All" ? "Instances" : group}</h2>
            <small>
              {shown.length} {shown.length === 1 ? "instance" : "instances"}
              {shown.length > 0 ? " · double-click to launch" : ""}
            </small>
          </div>
          <input
            className="search"
            type="text"
            placeholder="Search instances…"
            aria-label="Search instances by name or Minecraft version"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
          <div className="spacer" />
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
            <Icon name="refresh" /> Scan this PC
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
              : "Try another group or search."}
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
                  className={"tile inst-card" + (selected ? " sel" : "")}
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
                  {active && <span className="dot" />}
                  <div className="tile-art">
                    <PixelScene palette={paletteFor(i.id)} seed={i.id.length * 7 + 3} w={280} h={72} clouds={3} />
                    {i.group && <span className="tile-group">{i.group}</span>}
                  </div>
                  <div className="tile-content">
                    <div className="ico" style={{ background: i.icon }}>
                      {initials(i.name)}
                    </div>
                    <div className="tile-copy">
                      <div className="nm">{i.name}</div>
                      <div className="sub">{loaderLabel(i)}</div>
                    </div>
                  </div>
                  <div className="tile-foot">
                    <span className="tile-playtime">{formatPlayTime(i.playTimeSecs)}</span>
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
                  className={"inst-row" + (selected ? " sel" : "")}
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
                    <div className="sub">{loaderLabel(i)}</div>
                  </div>
                  {i.group && <span className="badge">{i.group}</span>}
                  <span className="inst-row-time">{formatPlayTime(i.playTimeSecs)}</span>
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
