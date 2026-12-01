import { useEffect, useMemo, useRef, useState } from "react";
import {
  api,
  errText,
  LogLine,
  SearchHit,
  ServerAddon,
  ServerConfig,
  ServerEntry,
  ServerInternetInfo,
  ServerSoftware,
} from "../lib/api";
import { initials } from "../lib/format";
import { useApp } from "../store/app";
import { Icon } from "./Icon";
import { paletteFor, PixelScene } from "./PixelScene";

type ServerTab = "console" | "addons" | "settings" | "properties";

const SOFTWARE_LIST: { id: ServerSoftware; label: string; desc: string }[] = [
  { id: "paper", label: "Paper", desc: "High-performance Bukkit/Spigot plugins" },
  { id: "purpur", label: "Purpur", desc: "Paper fork with extra gameplay tweaks & plugins" },
  { id: "fabric", label: "Fabric", desc: "Lightweight modded server (server mods)" },
  { id: "vanilla", label: "Vanilla", desc: "Official Mojang dedicated server" },
];

const SOFTWARE_COLORS: Record<string, string> = {
  paper: "#38bdf8",
  purpur: "#a855f7",
  fabric: "#f59e0b",
  vanilla: "#4ade80",
};

const EMPTY_LOGS: LogLine[] = [];

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function ServersPage() {
  const selectedId = useApp((s) => s.selectedId);
  const select = useApp((s) => s.select);
  const logsMap = useApp((s) => s.logs);
  const clearLogs = useApp((s) => s.clearLogs);
  const toast = useApp((s) => s.toast);

  const [servers, setServers] = useState<ServerEntry[]>([]);
  const [loadingList, setLoadingList] = useState(true);
  const [tab, setTab] = useState<ServerTab>("console");

  const [config, setConfig] = useState<ServerConfig | null>(null);
  const [dirty, setDirty] = useState(false);
  const [busy, setBusy] = useState(false);
  const [networkBusy, setNetworkBusy] = useState(false);
  const [internetInfo, setInternetInfo] = useState<ServerInternetInfo | null>(null);

  // New server modal
  const [createOpen, setCreateOpen] = useState(false);
  const [newName, setNewName] = useState("");
  const [newSoftware, setNewSoftware] = useState<ServerSoftware>("paper");
  const [swVersions, setSwVersions] = useState<string[]>([]);
  const [swLoading, setSwLoading] = useState(false);
  const [newVersion, setNewVersion] = useState("");
  const [creating, setCreating] = useState(false);

  // Console state
  const [cmdInput, setCmdInput] = useState("");
  const [logLevels, setLogLevels] = useState({ info: true, warn: true, error: true });
  const [logQuery, setLogQuery] = useState("");
  const [follow, setFollow] = useState(true);
  const logBoxRef = useRef<HTMLDivElement>(null);

  // Addons (plugins/mods)
  const [addonFolder, setAddonFolder] = useState("plugins");
  const [addons, setAddons] = useState<ServerAddon[]>([]);
  const [addonQuery, setAddonQuery] = useState("");
  const [addonHits, setAddonHits] = useState<SearchHit[]>([]);
  const [addonSearching, setAddonSearching] = useState(false);
  const [installingAddon, setInstallingAddon] = useState<string | null>(null);

  // Raw server.properties
  const [rawProps, setRawProps] = useState("");
  const [propsDirty, setPropsDirty] = useState(false);

  // Delete confirmation for standalone server
  const [confirmDelete, setConfirmDelete] = useState(false);

  const refreshList = async () => {
    try {
      const list = await api.listServers();
      setServers(list);
      if (list.length > 0 && (!selectedId || !list.some((s) => s.id === selectedId))) {
        select(list[0].id);
      }
    } catch (e) {
      toast(errText(e), "error");
    } finally {
      setLoadingList(false);
    }
  };

  useEffect(() => {
    void refreshList();
    const timer = window.setInterval(() => {
      api.listServers().then(setServers).catch(() => undefined);
    }, 2500);
    return () => window.clearInterval(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const cur = servers.find((s) => s.id === selectedId) ?? servers[0] ?? null;

  useEffect(() => {
    setConfirmDelete(false);
    if (!cur) {
      setConfig(null);
      setRawProps("");
      setAddons([]);
      return;
    }
    let active = true;
    setConfig(null);
    setDirty(false);
    setAddonHits([]);
    api
      .serverConfig(cur.id)
      .then((cfg) => active && setConfig(cfg))
      .catch((e) => active && toast(errText(e), "error"));
    api
      .readServerProperties(cur.id)
      .then((txt) => {
        if (active) {
          setRawProps(txt);
          setPropsDirty(false);
        }
      })
      .catch(() => undefined);
    if (["paper", "purpur", "fabric"].includes(cur.software)) {
      api
        .listServerAddons(cur.id)
        .then(([folder, list]) => {
          if (active) {
            setAddonFolder(folder);
            setAddons(list);
          }
        })
        .catch(() => undefined);
    } else {
      setAddons([]);
    }
    return () => {
      active = false;
    };
  }, [cur?.id]); // eslint-disable-line react-hooks/exhaustive-deps

  // Load versions when New Server modal opens or software changes
  useEffect(() => {
    if (!createOpen) return;
    let active = true;
    setSwLoading(true);
    api
      .serverSoftwareVersions(newSoftware)
      .then((vers) => {
        if (!active) return;
        setSwVersions(vers);
        setNewVersion(vers[0] ?? "");
      })
      .catch((e) => active && toast(errText(e), "error"))
      .finally(() => active && setSwLoading(false));
    return () => {
      active = false;
    };
  }, [createOpen, newSoftware]); // eslint-disable-line react-hooks/exhaustive-deps

  const rawLogs = cur ? (logsMap[cur.id] ?? EMPTY_LOGS) : EMPTY_LOGS;
  const serverLogs = useMemo(() => {
    const q = logQuery.trim().toLowerCase();
    const filtered = rawLogs.filter(
      (l) =>
        l.text.startsWith("[Server]") &&
        logLevels[l.level] &&
        (q === "" || l.text.toLowerCase().includes(q)),
    );
    return filtered.length > 1000 ? filtered.slice(filtered.length - 1000) : filtered;
  }, [rawLogs, logLevels, logQuery]);

  useEffect(() => {
    if (follow && logBoxRef.current) {
      logBoxRef.current.scrollTop = logBoxRef.current.scrollHeight;
    }
  }, [serverLogs, follow]);

  const standaloneServers = servers.filter((s) => s.standalone);
  const instanceServers = servers.filter((s) => !s.standalone);
  const onlineCount = servers.filter((s) => s.running).length;

  const updateConfig = (patch: Partial<ServerConfig>) => {
    if (!config) return;
    setConfig({ ...config, ...patch });
    setDirty(true);
  };

  const save = async (cfg = config) => {
    if (!cur || !cfg) return;
    await api.saveServerConfig(cur.id, cfg);
    setConfig(cfg);
    setDirty(false);
    const refreshed = await api.readServerProperties(cur.id).catch(() => null);
    if (refreshed !== null) {
      setRawProps(refreshed);
      setPropsDirty(false);
    }
  };

  const start = async () => {
    if (!cur || !config) return;
    setBusy(true);
    try {
      await save(config);
      await api.startServer(cur.id);
      await refreshList();
      toast(`${cur.name} server starting`);
    } catch (e) {
      toast(errText(e), "error");
    } finally {
      setBusy(false);
    }
  };

  const stop = async () => {
    if (!cur) return;
    setBusy(true);
    try {
      await api.stopServer(cur.id);
      await refreshList();
      toast(`${cur.name} server stopped`);
    } catch (e) {
      toast(errText(e), "error");
    } finally {
      setBusy(false);
    }
  };

  const sendCommand = async (raw?: string) => {
    if (!cur) return;
    const cmd = (raw ?? cmdInput).trim();
    if (!cmd) return;
    try {
      await api.sendServerCommand(cur.id, cmd);
      if (raw === undefined) setCmdInput("");
    } catch (e) {
      toast(errText(e), "error");
    }
  };

  const handleCreateServer = async () => {
    setCreating(true);
    try {
      const created = await api.createServer(newName, newSoftware, newVersion);
      setCreateOpen(false);
      setNewName("");
      await refreshList();
      select(created.id);
      setTab("settings");
      toast(`Created ${created.software} ${created.mcVersion} server`);
    } catch (e) {
      toast(errText(e), "error");
    } finally {
      setCreating(false);
    }
  };

  const handleDeleteServer = async () => {
    if (!cur) return;
    try {
      await api.deleteServer(cur.id);
      setConfirmDelete(false);
      toast(`Deleted server ${cur.name}`);
      await refreshList();
    } catch (e) {
      toast(errText(e), "error");
    }
  };

  const reloadAddons = async () => {
    if (!cur) return;
    const [folder, list] = await api.listServerAddons(cur.id);
    setAddonFolder(folder);
    setAddons(list);
  };

  const searchAddons = async () => {
    if (!cur) return;
    setAddonSearching(true);
    try {
      const isPlugin = cur.software === "paper" || cur.software === "purpur";
      const res = await api.modrinthSearch({
        query: addonQuery,
        projectType: isPlugin ? "plugin" : "mod",
        mcVersion: cur.mcVersion,
        loader: cur.software,
        categories: [],
        sort: "downloads",
        offset: 0,
        limit: 12,
      });
      setAddonHits(res.hits);
    } catch (e) {
      toast(errText(e), "error");
    } finally {
      setAddonSearching(false);
    }
  };

  const installAddon = async (hit: SearchHit) => {
    if (!cur) return;
    setInstallingAddon(hit.projectId);
    try {
      const fname = await api.installServerAddon(cur.id, hit.projectId);
      await reloadAddons();
      toast(`Installed ${fname}`);
    } catch (e) {
      toast(errText(e), "error");
    } finally {
      setInstallingAddon(null);
    }
  };

  const refreshInternetInfo = async () => {
    setNetworkBusy(true);
    try {
      setInternetInfo(await api.serverInternetInfo());
    } catch (e) {
      toast(errText(e), "error");
    } finally {
      setNetworkBusy(false);
    }
  };

  const copyText = async (val: string, msg = "Copied to clipboard") => {
    try {
      await navigator.clipboard.writeText(val);
      toast(msg);
    } catch {
      toast("Could not access clipboard", "error");
    }
  };

  const renderServerItem = (srv: ServerEntry) => {
    const isSel = cur?.id === srv.id;
    const color = SOFTWARE_COLORS[srv.software] ?? "#64748b";
    return (
      <button
        key={srv.id}
        className={"srv-item" + (isSel ? " on" : "")}
        onClick={() => select(srv.id)}
      >
        <div className="ico" style={{ background: color }}>
          {initials(srv.name)}
        </div>
        <div className="srv-item-copy">
          <div className="nm">{srv.name}</div>
          <div className="sub">
            {srv.software.toUpperCase()} · {srv.mcVersion}
          </div>
        </div>
        <span
          className={"srv-status-dot " + (srv.running ? "online" : srv.supported ? "idle" : "off")}
          title={srv.running ? "Online" : srv.supported ? "Ready" : "Unsupported"}
        />
      </button>
    );
  };

  const supportsAddons = cur ? ["paper", "purpur", "fabric"].includes(cur.software) : false;

  return (
    <>
      <aside className="srv-sidebar">
        <div className="srv-side-head">
          <span>Dedicated Hosting</span>
          <div className="row" style={{ marginBottom: 10 }}>
            <h2>Servers</h2>
            {onlineCount > 0 && <span className="srv-live-pill">{onlineCount} online</span>}
          </div>
          <button className="btn primary block" onClick={() => setCreateOpen(true)}>
            <Icon name="plus" /> New Server
          </button>
        </div>

        <div className="srv-list">
          {standaloneServers.length > 0 && (
            <>
              <div className="srv-group-label">Dedicated Servers</div>
              {standaloneServers.map(renderServerItem)}
            </>
          )}
          {instanceServers.length > 0 && (
            <>
              <div className="srv-group-label">Instance Servers</div>
              {instanceServers.map(renderServerItem)}
            </>
          )}
          {!loadingList && servers.length === 0 && (
            <div className="muted" style={{ padding: 12, fontSize: 12 }}>
              Click &ldquo;New Server&rdquo; to create a Paper, Purpur, Fabric, or Vanilla server.
            </div>
          )}
        </div>
      </aside>

      <div className="srv-workspace">
        {!cur ? (
          <div className="empty">
            <h3>Host your first Minecraft server</h3>
            <p className="muted">
              Create a standalone Paper, Purpur, Fabric, or Vanilla server with plugins, live console, and custom settings.
            </p>
            <button className="btn primary" onClick={() => setCreateOpen(true)}>
              <Icon name="plus" /> Create server
            </button>
          </div>
        ) : (
          <>
            <div className="srv-hero">
              <PixelScene
                palette={paletteFor(cur.id)}
                seed={cur.id.length * 7 + 3}
                w={420}
                h={110}
                clouds={3}
                className="herobg"
              />
              <div className="srv-hero-inner">
                <div className="srv-hero-id">
                  <div className="ico" style={{ background: SOFTWARE_COLORS[cur.software] ?? "#64748b" }}>
                    {initials(cur.name)}
                  </div>
                  <div>
                    <div className="row wrap" style={{ gap: 8 }}>
                      <span className="details-kicker">
                        {cur.standalone ? "Dedicated Server" : "Instance Server"}
                      </span>
                      <span className={"srv-badge " + (cur.running ? "online" : "offline")}>
                        {cur.running ? "ONLINE" : "OFFLINE"}
                      </span>
                      <span className="badge">{cur.software.toUpperCase()}</span>
                      {config && <span className="badge">:{config.port}</span>}
                    </div>
                    <h1>{cur.name}</h1>
                    <div className="muted">
                      Minecraft {cur.mcVersion} · {cur.software}
                      {config ? ` · ${config.minRamMb}–${config.maxRamMb} MB RAM` : ""}
                    </div>
                  </div>
                </div>
                <div className="row wrap" style={{ gap: 8 }}>
                  {!cur.running ? (
                    <button
                      className="btn primary big"
                      disabled={busy || !cur.supported || !config?.eulaAccepted}
                      onClick={start}
                    >
                      <Icon name="play" /> {busy ? "Starting…" : "Start server"}
                    </button>
                  ) : (
                    <button className="btn danger big" disabled={busy} onClick={stop}>
                      <Icon name="stop" /> {busy ? "Stopping…" : "Stop server"}
                    </button>
                  )}
                  <button
                    className="btn"
                    onClick={() => api.openServerFolder(cur.id).catch((e) => toast(errText(e), "error"))}
                  >
                    <Icon name="folder" /> Folder
                  </button>
                  {cur.standalone &&
                    (confirmDelete ? (
                      <div className="row" style={{ gap: 6 }}>
                        <button className="btn danger" onClick={handleDeleteServer}>
                          Confirm delete
                        </button>
                        <button className="btn" onClick={() => setConfirmDelete(false)}>
                          Cancel
                        </button>
                      </div>
                    ) : (
                      <button
                        className="btn danger"
                        disabled={cur.running}
                        onClick={() => setConfirmDelete(true)}
                      >
                        <Icon name="trash" /> Delete
                      </button>
                    ))}
                </div>
              </div>
            </div>

            {!cur.supported && (
              <div className="banner warn">
                Server hosting supports Paper, Purpur, Fabric, and Vanilla. {cur.name} uses {cur.software}.
              </div>
            )}
            {config && !config.eulaAccepted && cur.supported && (
              <div className="banner warn">
                Accept the Minecraft EULA in Settings (or below) before starting this server.{" "}
                <button className="btn" style={{ marginLeft: "auto" }} onClick={() => setTab("settings")}>
                  Go to Settings
                </button>
              </div>
            )}

            <div className="tabs srv-tabs">
              <button className={tab === "console" ? "on" : ""} onClick={() => setTab("console")}>
                Console &amp; Network
              </button>
              <button className={tab === "addons" ? "on" : ""} onClick={() => setTab("addons")}>
                {cur.software === "fabric" ? "Server Mods" : "Plugins"} ({addons.length})
              </button>
              <button className={tab === "settings" ? "on" : ""} onClick={() => setTab("settings")}>
                Settings {dirty ? "•" : ""}
              </button>
              <button className={tab === "properties" ? "on" : ""} onClick={() => setTab("properties")}>
                server.properties {propsDirty ? "•" : ""}
              </button>
            </div>

            {tab === "console" && (
              <div className="srv-console-layout">
                <div className="card srv-console-card">
                  <div className="head srv-console-head">
                    <Icon name="terminal" />
                    <b>Live Console</b>
                    {(["info", "warn", "error"] as const).map((lv) => (
                      <button
                        key={lv}
                        className={"pill " + lv + (logLevels[lv] ? " on" : "")}
                        onClick={() => setLogLevels({ ...logLevels, [lv]: !logLevels[lv] })}
                      >
                        {lv[0].toUpperCase() + lv.slice(1)}
                      </button>
                    ))}
                    <input
                      type="text"
                      placeholder="Filter logs…"
                      value={logQuery}
                      onChange={(e) => setLogQuery(e.target.value)}
                      style={{ height: 26, width: 150 }}
                    />
                    <button className={"pill" + (follow ? " on" : "")} onClick={() => setFollow(!follow)}>
                      Follow
                    </button>
                    <div className="spacer" />
                    <button
                      className="btn ghost"
                      style={{ height: 24 }}
                      onClick={() => copyText(serverLogs.map((l) => l.text).join("\n"), "Server log copied")}
                    >
                      <Icon name="copy" /> Copy
                    </button>
                    <button className="btn ghost" style={{ height: 24 }} onClick={() => clearLogs(cur.id)}>
                      Clear
                    </button>
                  </div>
                  <div className="lines srv-console-lines" ref={logBoxRef}>
                    {serverLogs.length === 0 ? (
                      <span className="l-info" style={{ opacity: 0.6 }}>
                        Start the server to stream live console output and run commands.
                      </span>
                    ) : (
                      serverLogs.map((l, idx) => (
                        <div key={idx} className={"l-" + l.level}>
                          {l.text.replace(/^\[Server\]\s*/, "")}
                        </div>
                      ))
                    )}
                  </div>
                  <div className="srv-cmd-bar">
                    <input
                      type="text"
                      placeholder={
                        cur.running
                          ? "Send server command (e.g. say Hello, op Steve, list, save-all)…"
                          : "Start the server to send console commands"
                      }
                      value={cmdInput}
                      disabled={!cur.running}
                      onChange={(e) => setCmdInput(e.target.value)}
                      onKeyDown={(e) => e.key === "Enter" && void sendCommand()}
                    />
                    <button className="btn primary" disabled={!cur.running || !cmdInput.trim()} onClick={() => void sendCommand()}>
                      Send
                    </button>
                    {cur.running && (
                      <div className="row" style={{ gap: 4 }}>
                        {["list", "save-all", "tps"].map((qcmd) => (
                          <button key={qcmd} className="pill" onClick={() => void sendCommand(qcmd)}>
                            /{qcmd}
                          </button>
                        ))}
                      </div>
                    )}
                  </div>
                </div>

                {config && (
                  <div className="card srv-net-card">
                    <div className="row" style={{ marginBottom: 10 }}>
                      <h3 style={{ margin: 0 }}>Connection addresses</h3>
                      <div className="spacer" />
                      <button className="btn" disabled={networkBusy} onClick={refreshInternetInfo}>
                        <Icon name="refresh" /> {networkBusy ? "Detecting…" : "Detect LAN & IP"}
                      </button>
                    </div>
                    <div className="srv-addr-list">
                      <div className="srv-addr-item">
                        <div>
                          <span className="srv-addr-label">This PC (Localhost)</span>
                          <code>localhost:{config.port}</code>
                        </div>
                        <button className="btn" onClick={() => copyText(`localhost:${config.port}`, "Local address copied")}>
                          <Icon name="copy" /> Copy
                        </button>
                      </div>
                      <div className="srv-addr-item">
                        <div>
                          <span className="srv-addr-label">LAN / Home Wi-Fi</span>
                          <code>
                            {internetInfo
                              ? internetInfo.lanIp
                                ? `${internetInfo.lanIp}:${config.port}`
                                : "unavailable"
                              : "Click Detect LAN & IP"}
                          </code>
                        </div>
                        {internetInfo?.lanIp && (
                          <button
                            className="btn"
                            onClick={() => copyText(`${internetInfo.lanIp}:${config.port}`, "LAN address copied")}
                          >
                            <Icon name="copy" /> Copy
                          </button>
                        )}
                      </div>
                      <div className="srv-addr-item">
                        <div>
                          <span className="srv-addr-label">Public Internet (api.ipify.org)</span>
                          <code>
                            {internetInfo
                              ? internetInfo.publicIp
                                ? `${internetInfo.publicIp}:${config.port}`
                                : "unavailable"
                              : "Click Detect LAN & IP"}
                          </code>
                        </div>
                        {internetInfo?.publicIp && (
                          <button
                            className="btn"
                            onClick={() => copyText(`${internetInfo.publicIp}:${config.port}`, "Internet address copied")}
                          >
                            <Icon name="copy" /> Copy
                          </button>
                        )}
                      </div>
                    </div>
                    <div className="hint" style={{ marginTop: 10 }}>
                      Forward TCP port <code>{config.port}</code> on your router to your LAN IP for external players.
                    </div>
                  </div>
                )}
              </div>
            )}

            {tab === "addons" && (
              <div className="srv-grid">
                <div className="card">
                  <div className="row" style={{ marginBottom: 10 }}>
                    <h3 style={{ margin: 0 }}>
                      Installed {cur.software === "fabric" ? "mods" : "plugins"} ({addons.length})
                    </h3>
                    <div className="spacer" />
                    {supportsAddons && (
                      <button
                        className="btn"
                        onClick={() =>
                          api.openServerAddonsFolder(cur.id, addonFolder).catch((e) => toast(errText(e), "error"))
                        }
                      >
                        <Icon name="folder" /> Open {addonFolder}/
                      </button>
                    )}
                  </div>
                  {!supportsAddons ? (
                    <div className="muted">
                      Vanilla servers don&apos;t support plugins or mods. Create a Paper, Purpur, or Fabric server to add them.
                    </div>
                  ) : addons.length === 0 ? (
                    <div className="muted">
                      No {addonFolder} installed yet. Search Modrinth on the right or drop `.jar` files into <code>{addonFolder}/</code>.
                    </div>
                  ) : (
                    <div className="modlist" style={{ maxHeight: 420 }}>
                      {addons.map((a) => (
                        <div key={a.filename} className={"modrow" + (a.enabled ? "" : " off")}>
                          <div className="grow">
                            <div className="mptitle">{a.name}</div>
                            <div className="mpsum">{formatBytes(a.sizeBytes)} · {a.filename}</div>
                          </div>
                          <button
                            type="button"
                            className={"toggle" + (a.enabled ? " on" : "")}
                            onClick={() =>
                              api
                                .toggleServerAddon(cur.id, a.filename, !a.enabled)
                                .then(reloadAddons)
                                .catch((e) => toast(errText(e), "error"))
                            }
                            aria-pressed={a.enabled}
                          />
                          <button
                            className="btn danger"
                            onClick={() =>
                              api
                                .deleteServerAddon(cur.id, a.filename)
                                .then(reloadAddons)
                                .catch((e) => toast(errText(e), "error"))
                            }
                            aria-label={"Remove " + a.name}
                          >
                            <Icon name="trash" />
                          </button>
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                {supportsAddons && (
                  <div className="card">
                    <h3>Browse Modrinth ({cur.software} {cur.mcVersion})</h3>
                    <div className="row" style={{ marginBottom: 10 }}>
                      <input
                        type="text"
                        placeholder={
                          cur.software === "fabric" ? "Search Fabric server mods…" : "Search Paper/Purpur plugins (e.g. EssentialsX, LuckPerms)…"
                        }
                        value={addonQuery}
                        onChange={(e) => setAddonQuery(e.target.value)}
                        onKeyDown={(e) => e.key === "Enter" && void searchAddons()}
                        style={{ flex: 1 }}
                      />
                      <button className="btn primary" disabled={addonSearching} onClick={() => void searchAddons()}>
                        <Icon name="search" /> {addonSearching ? "Searching…" : "Search"}
                      </button>
                    </div>
                    <div className="mplist" style={{ height: 380 }}>
                      {addonHits.length === 0 ? (
                        <div className="muted" style={{ padding: 14 }}>
                          Search Modrinth to install {cur.software === "fabric" ? "server mods" : "plugins"} compatible with Minecraft {cur.mcVersion}.
                        </div>
                      ) : (
                        addonHits.map((h) => (
                          <div key={h.projectId} className="mprow" style={{ cursor: "default" }}>
                            {h.iconUrl ? (
                              <img className="mricon" width={36} height={36} src={h.iconUrl} alt="" />
                            ) : (
                              <div className="mricon fallback" style={{ width: 36, height: 36 }}>
                                {initials(h.title)}
                              </div>
                            )}
                            <div className="grow" style={{ minWidth: 0 }}>
                              <div className="mptitle">{h.title}</div>
                              <div className="mpsum">{h.description}</div>
                            </div>
                            <button
                              className="btn primary"
                              disabled={installingAddon !== null}
                              onClick={() => void installAddon(h)}
                            >
                              {installingAddon === h.projectId ? "Installing…" : "Install"}
                            </button>
                          </div>
                        ))
                      )}
                    </div>
                  </div>
                )}
              </div>
            )}

            {tab === "settings" && config && (
              <div className="srv-grid">
                <div className="card">
                  <h3>Server settings</h3>
                  <div className="srv-form-row">
                    <label className="srv-field">
                      <span>Server port</span>
                      <input
                        type="number"
                        min={1024}
                        max={65535}
                        value={config.port}
                        disabled={cur.running || busy}
                        onChange={(e) => updateConfig({ port: Number(e.target.value) })}
                      />
                    </label>
                    <label className="srv-field">
                      <span>Max players</span>
                      <input
                        type="number"
                        min={1}
                        max={100}
                        value={config.maxPlayers}
                        disabled={cur.running || busy}
                        onChange={(e) => updateConfig({ maxPlayers: Number(e.target.value) })}
                      />
                    </label>
                  </div>

                  <label className="srv-field" style={{ marginBottom: 12 }}>
                    <span>Server MOTD</span>
                    <input
                      type="text"
                      value={config.motd}
                      disabled={cur.running || busy}
                      onChange={(e) => updateConfig({ motd: e.target.value })}
                    />
                  </label>

                  <div className="srv-form-row">
                    <label className="srv-field">
                      <span>Gamemode</span>
                      <select
                        value={config.gamemode}
                        disabled={cur.running || busy}
                        onChange={(e) => updateConfig({ gamemode: e.target.value })}
                      >
                        <option value="survival">Survival</option>
                        <option value="creative">Creative</option>
                        <option value="adventure">Adventure</option>
                        <option value="spectator">Spectator</option>
                      </select>
                    </label>
                    <label className="srv-field">
                      <span>Difficulty</span>
                      <select
                        value={config.difficulty}
                        disabled={cur.running || busy}
                        onChange={(e) => updateConfig({ difficulty: e.target.value })}
                      >
                        <option value="peaceful">Peaceful</option>
                        <option value="easy">Easy</option>
                        <option value="normal">Normal</option>
                        <option value="hard">Hard</option>
                      </select>
                    </label>
                  </div>

                  <div className="srv-form-row">
                    <label className="srv-field">
                      <span>Min RAM (MB)</span>
                      <input
                        type="number"
                        min={512}
                        max={32768}
                        step={256}
                        value={config.minRamMb}
                        disabled={cur.running || busy}
                        onChange={(e) => updateConfig({ minRamMb: Number(e.target.value) })}
                      />
                    </label>
                    <label className="srv-field">
                      <span>Max RAM (MB)</span>
                      <input
                        type="number"
                        min={512}
                        max={65536}
                        step={256}
                        value={config.maxRamMb}
                        disabled={cur.running || busy}
                        onChange={(e) => updateConfig({ maxRamMb: Number(e.target.value) })}
                      />
                    </label>
                  </div>

                  <label className="srv-field" style={{ marginBottom: 12 }}>
                    <span>View distance (chunks)</span>
                    <input
                      type="number"
                      min={2}
                      max={32}
                      value={config.viewDistance}
                      disabled={cur.running || busy}
                      onChange={(e) => updateConfig({ viewDistance: Number(e.target.value) })}
                    />
                  </label>

                  <div className="row" style={{ marginTop: 8 }}>
                    <button
                      className="btn primary"
                      disabled={cur.running || busy || !dirty}
                      onClick={() =>
                        save()
                          .then(() => toast("Server settings saved"))
                          .catch((e) => toast(errText(e), "error"))
                      }
                    >
                      <Icon name="check" /> {dirty ? "Save settings" : "Saved"}
                    </button>
                  </div>
                </div>

                <div className="card">
                  <h3>Security &amp; rules</h3>
                  <div className="srv-switch-row">
                    <div>
                      <strong>Online mode</strong>
                      <div className="hint">Verify Microsoft / Minecraft accounts before joining</div>
                    </div>
                    <button
                      type="button"
                      className={"toggle" + (config.onlineMode ? " on" : "")}
                      disabled={cur.running || busy}
                      onClick={() => updateConfig({ onlineMode: !config.onlineMode })}
                      aria-pressed={config.onlineMode}
                    />
                  </div>
                  {!config.onlineMode && (
                    <div className="srv-warn-box">
                      Offline mode skips account verification and allows name impersonation. Keep it private on LAN only.
                    </div>
                  )}

                  <div className="srv-switch-row">
                    <div>
                      <strong>PvP enabled</strong>
                      <div className="hint">Allow players to damage each other</div>
                    </div>
                    <button
                      type="button"
                      className={"toggle" + (config.pvp ? " on" : "")}
                      disabled={cur.running || busy}
                      onClick={() => updateConfig({ pvp: !config.pvp })}
                      aria-pressed={config.pvp}
                    />
                  </div>

                  <div className="srv-switch-row">
                    <div>
                      <strong>Whitelist</strong>
                      <div className="hint">Only allow whitelisted players to join</div>
                    </div>
                    <button
                      type="button"
                      className={"toggle" + (config.whitelist ? " on" : "")}
                      disabled={cur.running || busy}
                      onClick={() => updateConfig({ whitelist: !config.whitelist })}
                      aria-pressed={config.whitelist}
                    />
                  </div>

                  <label className="srv-eula-row">
                    <input
                      type="checkbox"
                      checked={config.eulaAccepted}
                      disabled={cur.running || busy || config.eulaAccepted}
                      onChange={(e) => updateConfig({ eulaAccepted: e.target.checked })}
                    />
                    <span>
                      I have read and agree to the{" "}
                      <a href="https://www.minecraft.net/eula" target="_blank" rel="noreferrer">
                        Minecraft EULA
                      </a>
                      .
                    </span>
                  </label>
                </div>
              </div>
            )}

            {tab === "properties" && (
              <div className="card">
                <div className="row" style={{ marginBottom: 10 }}>
                  <h3 style={{ margin: 0 }}>server.properties</h3>
                  <div className="spacer" />
                  <button
                    className="btn"
                    onClick={() =>
                      api
                        .readServerProperties(cur.id)
                        .then((txt) => {
                          setRawProps(txt);
                          setPropsDirty(false);
                        })
                        .catch((e) => toast(errText(e), "error"))
                    }
                  >
                    <Icon name="refresh" /> Reload
                  </button>
                  <button
                    className="btn primary"
                    disabled={cur.running || !propsDirty}
                    onClick={() =>
                      api
                        .saveServerProperties(cur.id, rawProps)
                        .then(async () => {
                          setPropsDirty(false);
                          setConfig(await api.serverConfig(cur.id));
                          toast("Saved server.properties");
                        })
                        .catch((e) => toast(errText(e), "error"))
                    }
                  >
                    <Icon name="check" /> Save file
                  </button>
                </div>
                <textarea
                  className="srv-props-editor"
                  rows={18}
                  value={rawProps}
                  disabled={cur.running}
                  placeholder="# server.properties will be generated on first start or save"
                  onChange={(e) => {
                    setRawProps(e.target.value);
                    setPropsDirty(true);
                  }}
                />
              </div>
            )}
          </>
        )}
      </div>

      {createOpen && (
        <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && setCreateOpen(false)}>
          <div className="modal">
            <div className="mhead">
              Create Dedicated Server
              <button className="btn ghost" onClick={() => setCreateOpen(false)} aria-label="Close">
                <Icon name="x" />
              </button>
            </div>
            <div className="mbody">
              <div className="field">
                <label>Server name</label>
                <input
                  type="text"
                  placeholder="e.g. Friends SMP"
                  value={newName}
                  onChange={(e) => setNewName(e.target.value)}
                />
              </div>

              <div className="srv-sw-grid">
                {SOFTWARE_LIST.map((sw) => (
                  <button
                    key={sw.id}
                    type="button"
                    className={"tier" + (newSoftware === sw.id ? " on" : "")}
                    onClick={() => setNewSoftware(sw.id)}
                    style={{ textAlign: "left" }}
                  >
                    <div className="tier-name">{sw.label}</div>
                    <div className="tier-text">{sw.desc}</div>
                  </button>
                ))}
              </div>

              <div className="field" style={{ marginTop: 12 }}>
                <label>Minecraft version</label>
                <select
                  value={newVersion}
                  disabled={swLoading || swVersions.length === 0}
                  onChange={(e) => setNewVersion(e.target.value)}
                >
                  {swLoading ? (
                    <option>Loading versions…</option>
                  ) : (
                    swVersions.map((v) => (
                      <option key={v} value={v}>
                        {v}
                      </option>
                    ))
                  )}
                </select>
              </div>
            </div>
            <div className="mfoot">
              <button className="btn" onClick={() => setCreateOpen(false)}>
                Cancel
              </button>
              <button
                className="btn primary"
                disabled={creating || !newName.trim() || !newVersion}
                onClick={() => void handleCreateServer()}
              >
                {creating ? "Creating…" : "Create server"}
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
