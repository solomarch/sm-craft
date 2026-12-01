import { useEffect, useState } from "react";
import { api, errText, ServerConfig } from "../lib/api";
import { formatPlayTime, initials, loaderLabel, progressPct, stateText } from "../lib/format";
import { isActive, useApp } from "../store/app";
import { Icon } from "./Icon";
import { paletteFor, PixelScene } from "./PixelScene";

export function DetailsPanel() {
  const id = useApp((s) => s.selectedId);
  const inst = useApp((s) => s.instances.find((i) => i.id === id));
  const states = useApp((s) => s.states);
  const progress = useApp((s) => s.progress);
  const accounts = useApp((s) => s.accounts);
  const launch = useApp((s) => s.launch);
  const kill = useApp((s) => s.kill);
  const openModal = useApp((s) => s.openModal);
  const toggleConsole = useApp((s) => s.toggleConsole);
  const deleteInstance = useApp((s) => s.deleteInstance);
  const toast = useApp((s) => s.toast);
  const [confirm, setConfirm] = useState(false);

  if (!inst) {
    return (
      <div className="details">
        <div className="details-empty">
          <Icon name="grid" />
          <strong>Pick an instance</strong>
          <span>Its launch, mods, worlds and settings will appear here.</span>
        </div>
      </div>
    );
  }

  const running = isActive(states, inst.id);
  const st = states[inst.id];
  const pr = progress[inst.id];
  const pct = progressPct(pr);
  const acc =
    accounts.accounts.find((a) => a.id === inst.accountId) ??
    accounts.accounts.find((a) => a.id === accounts.active) ??
    accounts.accounts[0];

  const openFolder = async () => {
    try {
      await api.openInstanceFolder(inst.id);
    } catch (e) {
      toast(errText(e), "error");
    }
  };

  return (
    <div className="details">
      <div className="details-art">
        <PixelScene palette={paletteFor(inst.id)} seed={inst.id.length * 7 + 3} w={320} h={72} clouds={2} />
      </div>
      <div className="details-head">
        <div className="ico" style={{ background: inst.icon }}>
          {initials(inst.name)}
        </div>
        <div>
          <span className="details-kicker">Selected instance</span>
          <div className="title">{inst.name}</div>
          <div className="meta">{loaderLabel(inst)} · Minecraft {inst.mcVersion}</div>
        </div>
      </div>

      {running ? (
        <button className="btn danger block big" onClick={() => kill(inst.id)}>
          <Icon name="stop" /> Stop
        </button>
      ) : (
        <button className="btn primary block big" onClick={() => launch(inst.id)}>
          <Icon name="play" /> Launch
        </button>
      )}

      {(running || (st && st.state !== "stopped")) && st && (
        <div className="status">
          {stateText(st)}
          {pr && running && st.state !== "running" ? ` · ${pr.stage}` : ""}
          {pct !== null && running && st.state !== "running" && (
            <div className="bar">
              <i style={{ width: pct + "%" }} />
            </div>
          )}
        </div>
      )}

      <div className="instance-summary">
        <div><span>Playtime</span><strong>{formatPlayTime(inst.playTimeSecs)}</strong></div>
        <div><span>Account</span><strong>{acc?.username ?? "None"}</strong></div>
      </div>

      <div className="details-section">
        <div className="details-label">Manage</div>
        <div className="instance-actions">
        <button className="btn block" onClick={() => openModal("edit")}>
          <Icon name="edit" /> Edit instance
        </button>
        <button className="btn block" onClick={() => openModal("mods")}>
          <Icon name="puzzle" /> Mods
        </button>
        <button className="btn block" onClick={() => openModal("maps")}>
          <Icon name="folder" /> Maps &amp; worlds
        </button>
        <button className="btn block" onClick={() => toggleConsole()}>
          <Icon name="terminal" /> Live console
        </button>
        <button className="btn block" onClick={() => openModal("logs")}>
          <Icon name="file" /> Log files
        </button>
        <button className="btn block" onClick={openFolder}>
          <Icon name="folder" /> Open .minecraft folder
        </button>
        </div>
        {confirm ? (
          <div className="row instance-delete-confirm">
            <button
              className="btn danger"
              style={{ flex: 1 }}
              onClick={() => {
                setConfirm(false);
                void deleteInstance(inst.id);
              }}
            >
              Delete
            </button>
            <button className="btn" style={{ flex: 1 }} onClick={() => setConfirm(false)}>
              Cancel
            </button>
          </div>
        ) : (
          <button className="btn danger block" onClick={() => setConfirm(true)} disabled={running}>
            <Icon name="trash" /> Delete
          </button>
        )}
      </div>
      <ServerHosting id={inst.id} loader={inst.loader} />
    </div>
  );
}

function ServerHosting({ id, loader }: { id: string; loader: string }) {
  const setPage = useApp((s) => s.setPage);
  const select = useApp((s) => s.select);
  const [config, setConfig] = useState<ServerConfig | null>(null);
  const [running, setRunning] = useState(false);
  const supported = ["", "vanilla", "fabric", "quilt"].includes(loader.toLowerCase());

  useEffect(() => {
    let active = true;
    Promise.all([api.serverConfig(id), api.serverRunning(id)])
      .then(([cfg, status]) => {
        if (active) {
          setConfig(cfg);
          setRunning(status);
        }
      })
      .catch(() => undefined);
    const timer = window.setInterval(() => {
      api.serverRunning(id).then((status) => {
        if (active) setRunning(status);
      }).catch(() => undefined);
    }, 3000);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [id]);

  return (
    <div className="details-section" style={{ marginTop: 12 }}>
      <div className="details-label">Server hosting</div>
      <div className="srv-mini-card">
        <div className="row" style={{ justifyContent: "space-between", marginBottom: 8 }}>
          <span className={"srv-badge " + (running ? "online" : "offline")}>
            {running ? "ONLINE" : supported ? "READY" : "UNSUPPORTED"}
          </span>
          <span className="muted" style={{ fontSize: 11 }}>
            {config ? `Port ${config.port}` : "Loading…"}
          </span>
        </div>
        <button
          className="btn block"
          onClick={() => {
            select(id);
            setPage("servers");
          }}
        >
          <Icon name="server" /> Open Server Manager
        </button>
      </div>
    </div>
  );
}
