import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, ClientModStatus, errText, ModEntry, ModUpdate, PlannedMod, SearchHit } from "../lib/api";
import { progressPct } from "../lib/format";
import { isActive, useApp } from "../store/app";
import { Icon } from "../components/Icon";
import { Booster } from "../components/Booster";
import { compact, MrIcon } from "../components/MrIcon";

type ModFilterMode = "all" | "enabled" | "disabled" | "deps";

function fmtSize(n: number): string {
  if (n >= 1_048_576) return (n / 1_048_576).toFixed(1) + " MB";
  return Math.max(1, Math.round(n / 1024)) + " KB";
}

function normModKey(s: string): string {
  return s.toLowerCase().replace(/[^a-z0-9]/g, "");
}

function filenameModKey(filename: string): string {
  const base = filename
    .replace(/\.jar(\.disabled)?$/i, "")
    .replace(/[-_+](fabric|neoforge|forge|quilt|mc\d[\d.]*|v?\d+\.\d+.*)$/i, "");
  return normModKey(base);
}

function editDistance(a: string, b: string): number {
  if (a === b) return 0;
  if (Math.abs(a.length - b.length) > 2) return 99;
  const dp = Array.from({ length: b.length + 1 }, (_, j) => j);
  for (let i = 1; i <= a.length; i++) {
    let prev = dp[0];
    dp[0] = i;
    for (let j = 1; j <= b.length; j++) {
      const tmp = dp[j];
      dp[j] = a[i - 1] === b[j - 1] ? prev : 1 + Math.min(prev, dp[j], dp[j - 1]);
      prev = tmp;
    }
  }
  return dp[b.length];
}

function fuzzyMatchText(query: string, target: string): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  const t = target.toLowerCase();
  if (t.includes(q)) return true;
  const qTokens = q.split(/\s+/).filter(Boolean);
  const tWords = t.split(/[\s\-_+.]+/).filter(Boolean);
  return qTokens.every((qt) =>
    t.includes(qt) || (qt.length >= 4 && tWords.some((w) => editDistance(qt, w) <= (qt.length >= 7 ? 2 : 1))),
  );
}

function scoreSearchHit(query: string, h: SearchHit): number {
  const q = query.trim().toLowerCase();
  if (!q) return 0;
  const title = h.title.toLowerCase();
  const slug = h.slug.toLowerCase();
  const desc = h.description.toLowerCase();
  if (title === q || slug === q) return 1000;
  let score = 0;
  if (title.startsWith(q)) score += 300;
  else if (title.includes(q)) score += 180;
  const qTokens = q.split(/\s+/).filter(Boolean);
  const tWords = (title + " " + slug).split(/[\s\-_+]+/).filter(Boolean);
  for (const qt of qTokens) {
    if (title.includes(qt) || slug.includes(qt)) score += 80;
    else if (desc.includes(qt)) score += 25;
    else if (qt.length >= 4 && tWords.some((w) => editDistance(qt, w) <= (qt.length >= 7 ? 2 : 1))) score += 50;
  }
  return score;
}

export function ModsModal() {
  const id = useApp((s) => s.selectedId);
  const inst = useApp((s) => s.instances.find((i) => i.id === id));
  const closeModal = useApp((s) => s.closeModal);
  const toast = useApp((s) => s.toast);
  const states = useApp((s) => s.states);
  const progress = useApp((s) => s.progress);
  const openModal = useApp((s) => s.openModal);

  const [tab, setTab] = useState<"installed" | "browse">("installed");
  const [mods, setMods] = useState<ModEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState<string | null>(null);
  const [updates, setUpdates] = useState<ModUpdate[] | null>(null);
  const [filter, setFilter] = useState("");
  const [statusFilter, setStatusFilter] = useState<ModFilterMode>("all");
  const [cm, setCm] = useState<ClientModStatus | null>(null);
  const [cmBusy, setCmBusy] = useState(false);
  const [showBoost, setShowBoost] = useState(false);

  const loadCm = useCallback(async () => {
    if (!id) return;
    try {
      setCm(await api.clientModStatus(id));
    } catch {
      setCm(null);
    }
  }, [id]);
  useEffect(() => {
    void loadCm();
  }, [loadCm]);

  const toggleCm = async () => {
    if (!id || !cm) return;
    setCmBusy(true);
    try {
      if (cm.installed) await api.clientModRemove(id);
      else await api.clientModInstall(id);
      toast(cm.installed ? "SM Craft Client removed" : "SM Craft Client installed. Press Right Shift in game.");
      await loadCm();
      await refresh();
    } catch (e) {
      toast(errText(e), "error");
    } finally {
      setCmBusy(false);
    }
  };

  const [query, setQuery] = useState("");
  const [source, setSource] = useState<"modrinth" | "curseforge">("modrinth");
  const [sort, setSort] = useState("downloads");
  const [hits, setHits] = useState<SearchHit[]>([]);
  const [total, setTotal] = useState(0);
  const [searching, setSearching] = useState(false);
  const [searchError, setSearchError] = useState<string | null>(null);
  const [plan, setPlan] = useState<{ hit: SearchHit; items: PlannedMod[]; source: "modrinth" | "curseforge" } | null>(null);
  const reqId = useRef(0);

  const running = !!inst && isActive(states, inst.id);
  const pr = inst ? progress[inst.id] : undefined;
  const pct = progressPct(pr);

  const refresh = useCallback(async () => {
    if (!id) return;
    setLoading(true);
    try {
      setMods(await api.listMods(id));
    } catch (e) {
      toast(errText(e), "error");
    } finally {
      setLoading(false);
    }
  }, [id, toast]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const search = useCallback(
    async (offset: number, overrideQuery?: string) => {
      if (!inst) return;
      const activeQuery = overrideQuery ?? query;
      const my = ++reqId.current;
      setSearching(true);
      setSearchError(null);
      try {
        const runQuery = async (qStr: string) => {
          const payload = {
            query: qStr,
            projectType: "mod" as const,
            mcVersion: inst.mcVersion,
            loader: inst.loader,
            categories: [],
            sort: qStr.trim() === "" && sort === "relevance" ? "downloads" : sort,
            offset,
            limit: 20,
          };
          return source === "curseforge"
            ? await api.curseforgeSearch(payload)
            : await api.modrinthSearch(payload);
        };

        let r = await runQuery(activeQuery);
        const trimmed = activeQuery.trim();
        // If a multi-word or slightly misspelled query returns nothing on page 0, broaden with fuzzy fallback tokens.
        if (offset === 0 && r.hits.length === 0 && trimmed.length >= 3) {
          const tokens = trimmed.split(/\s+/).filter((t) => t.length >= 3);
          const fallbacks: string[] = [];
          if (tokens.length > 1) fallbacks.push(tokens[0], tokens[tokens.length - 1]);
          if (trimmed.length >= 4) {
            const half = trimmed.slice(0, Math.max(3, Math.floor(trimmed.length * 0.6)));
            if (!fallbacks.includes(half)) fallbacks.push(half);
            const prefix3 = trimmed.slice(0, 3);
            if (!fallbacks.includes(prefix3)) fallbacks.push(prefix3);
          }
          for (const fb of fallbacks) {
            const alt = await runQuery(fb);
            if (my !== reqId.current) return;
            const matched = alt.hits.filter((h) => scoreSearchHit(trimmed, h) > 0);
            if (matched.length > 0) {
              r = { ...alt, hits: matched, totalHits: matched.length };
              break;
            }
          }
        }
        if (my !== reqId.current) return;
        const ranked =
          offset === 0 && trimmed
            ? [...r.hits].sort((a, b) => scoreSearchHit(trimmed, b) - scoreSearchHit(trimmed, a))
            : r.hits;
        setHits((h) => (offset === 0 ? ranked : h.concat(ranked)));
        setTotal(r.totalHits);
      } catch (e) {
        if (my === reqId.current) setSearchError(errText(e));
      } finally {
        if (my === reqId.current) setSearching(false);
      }
    },
    [inst, query, sort, source],
  );

  useEffect(() => {
    if (tab !== "browse") return;
    const t = setTimeout(() => void search(0), 220);
    return () => clearTimeout(t);
  }, [tab, search]);

  const stats = useMemo(() => {
    let enabled = 0;
    let deps = 0;
    let bytes = 0;
    for (const m of mods) {
      if (m.enabled) enabled++;
      if (!m.explicit) deps++;
      bytes += m.size;
    }
    return { enabled, disabled: mods.length - enabled, deps, bytes };
  }, [mods]);

  const shown = useMemo(() => {
    const q = filter.trim();
    return mods.filter((m) => {
      if (statusFilter === "enabled" && !m.enabled) return false;
      if (statusFilter === "disabled" && m.enabled) return false;
      if (statusFilter === "deps" && m.explicit) return false;
      if (q && !fuzzyMatchText(q, `${m.title} ${m.filename}`)) return false;
      return true;
    });
  }, [mods, filter, statusFilter]);

  const { installedIds, installedKeys } = useMemo(() => {
    const ids = new Set<string>();
    const keys = new Set<string>();
    for (const m of mods) {
      if (m.projectId) {
        ids.add(m.projectId);
        if (m.projectId.startsWith("cf:")) ids.add(m.projectId.slice(3));
      }
      const tk = normModKey(m.title);
      if (tk.length >= 3) keys.add(tk);
      const fk = filenameModKey(m.filename);
      if (fk.length >= 3) keys.add(fk);
    }
    return { installedIds: ids, installedKeys: keys };
  }, [mods]);

  if (!inst) return null;

  const modded = inst.loader !== "vanilla";

  const guard = async (label: string, fn: () => Promise<void>) => {
    setBusy(label);
    try {
      await fn();
    } catch (e) {
      toast(errText(e), "error");
    } finally {
      setBusy(null);
      await refresh();
    }
  };

  const toggle = (m: ModEntry) =>
    guard("toggle", async () => {
      await api.setModEnabled(inst.id, m.filename, !m.enabled);
    });

  const setAllEnabled = (enable: boolean) =>
    guard(enable ? "enable-all" : "disable-all", async () => {
      const targets = mods.filter((m) => m.enabled !== enable);
      for (const m of targets) {
        await api.setModEnabled(inst.id, m.filename, enable);
      }
      if (targets.length > 0) {
        toast(`${enable ? "Enabled" : "Disabled"} ${targets.length} mod${targets.length === 1 ? "" : "s"}`);
      }
    });

  const remove = (m: ModEntry) =>
    guard("remove", async () => {
      await api.removeMod(inst.id, m.filename);
      setUpdates(null);
    });

  const checkUpdates = () =>
    guard("check", async () => {
      const u = await api.checkModUpdates(inst.id);
      setUpdates(u);
      if (u.length === 0) toast("All mods are up to date");
    });

  const applyUpdate = (u: ModUpdate) =>
    guard("update", async () => {
      await api.updateMod(inst.id, u.filename, u.toVersionId);
      setUpdates((x) => (x ? x.filter((y) => y.filename !== u.filename) : x));
      toast(`${u.title} updated to ${u.toVersion}. The old file is in mods-backup.`);
    });

  const updateAll = () =>
    guard("update", async () => {
      for (const u of updates ?? []) await api.updateMod(inst.id, u.filename, u.toVersionId);
      toast(`Updated ${updates?.length ?? 0} mods. Old files are in mods-backup.`);
      setUpdates([]);
    });

  const askInstall = (hit: SearchHit) =>
    guard("plan:" + hit.projectId, async () => {
      const items =
        source === "curseforge"
          ? await api.curseforgePlanModInstall(inst.id, hit.projectId)
          : await api.planModInstall(inst.id, hit.projectId);
      if (items.length === 0) {
        toast(`${hit.title} is already installed`);
        return;
      }
      if (items.length === 1) {
        if (source === "curseforge") await api.curseforgeInstallMod(inst.id, hit.projectId);
        else await api.installMod(inst.id, hit.projectId);
        toast(`${hit.title} installed`);
        return;
      }
      setPlan({ hit, items, source });
    });

  const confirmInstall = () => {
    if (!plan) return;
    const { hit, source: src } = plan;
    setPlan(null);
    void guard("install", async () => {
      const done =
        src === "curseforge"
          ? await api.curseforgeInstallMod(inst.id, hit.projectId)
          : await api.installMod(inst.id, hit.projectId);
      toast(`Installed ${done.map((d) => d.title).join(", ")}`);
    });
  };

  const working = busy !== null;

  return (
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && closeModal()}>
      <div className="modal wide tall mods-modal">
        <div className="mhead">
          <div className="mods-head-title">
            <span>Mods · {inst.name}</span>
            <span className="mods-head-meta">
              {inst.mcVersion} · {inst.loader}
              {modded && mods.length > 0 ? ` · ${stats.enabled}/${mods.length} active · ${fmtSize(stats.bytes)}` : ""}
            </span>
          </div>
          <button className="btn ghost" onClick={closeModal} aria-label="Close">
            <Icon name="x" />
          </button>
        </div>

        {!modded ? (
          <div className="mbody">
            <div className="empty">
              <h3>This instance is Vanilla</h3>
              Mods need a mod loader. Choose Fabric, Quilt, Forge, or NeoForge in Edit instance, then come back here.
              <div style={{ marginTop: 10 }}>
                <button className="btn primary" onClick={() => openModal("edit")}>
                  Open Edit instance
                </button>
              </div>
            </div>
          </div>
        ) : (
          <>
            {cm && (
              <div className="cmbanner">
                <div>
                  <strong>SM Craft Client</strong> – in-game menu (Right Shift): FPS, CPS, keystrokes, coordinates,
                  armor, potion effects and more, movable on screen.
                  {cm.reason && !cm.installed && <div className="muted">{cm.reason}</div>}
                </div>
                <button
                  className={"btn " + (cm.installed ? "" : "primary")}
                  disabled={cmBusy || running || (!cm.installed && !!cm.reason)}
                  onClick={toggleCm}
                >
                  {cmBusy ? "Working…" : cm.installed ? "Remove" : "Install"}
                </button>
              </div>
            )}
            <div className="tabs">
              <button className={tab === "installed" ? "on" : ""} onClick={() => setTab("installed")}>
                Installed ({mods.length})
              </button>
              <button className={tab === "browse" ? "on" : ""} onClick={() => setTab("browse")}>
                Browse Mods
              </button>
              <div className="spacer" />
              {tab === "installed" && mods.length > 0 && (
                <div className="mods-bulk">
                  <button
                    className="btn ghost"
                    onClick={() => setAllEnabled(true)}
                    disabled={working || running || stats.disabled === 0}
                    title="Enable all installed mods"
                  >
                    Enable all
                  </button>
                  <button
                    className="btn ghost"
                    onClick={() => setAllEnabled(false)}
                    disabled={working || running || stats.enabled === 0}
                    title="Disable all installed mods"
                  >
                    Disable all
                  </button>
                </div>
              )}
            </div>
            {running && (
              <div className="banner warn">The game is running. Changes to mods apply the next time you launch.</div>
            )}
            {busy && pr && (
              <div className="banner">
                {pr.stage}
                {pct !== null && (
                  <div className="bar">
                    <i style={{ width: pct + "%" }} />
                  </div>
                )}
              </div>
            )}

            {tab === "installed" && (
              <div className="mbody">
                <div className="row wrap" style={{ marginBottom: 8 }}>
                  <div className="searchbox" style={{ flex: 1, minWidth: 160 }}>
                    <Icon name="search" />
                    <input
                      type="text"
                      placeholder="Filter installed mods or filenames…"
                      value={filter}
                      onChange={(e) => setFilter(e.target.value)}
                    />
                  </div>
                  <button className="btn" onClick={checkUpdates} disabled={working || running}>
                    <Icon name="refresh" /> {busy === "check" ? "Checking…" : "Check updates"}
                  </button>
                  <button
                    className={"btn " + (showBoost ? "primary" : "")}
                    onClick={() => setShowBoost((v) => !v)}
                    title="Installs the FPS mods and tunes settings for this PC"
                  >
                    <Icon name="bolt" /> FPS Booster
                  </button>
                </div>

                {mods.length > 0 && (
                  <div className="mods-filter-bar" role="tablist" aria-label="Filter mods by status">
                    <button
                      role="tab"
                      aria-selected={statusFilter === "all"}
                      className={"gchip" + (statusFilter === "all" ? " on" : "")}
                      onClick={() => setStatusFilter("all")}
                    >
                      <span>All</span>
                      <span className="gcount">{mods.length}</span>
                    </button>
                    <button
                      role="tab"
                      aria-selected={statusFilter === "enabled"}
                      className={"gchip" + (statusFilter === "enabled" ? " on" : "")}
                      onClick={() => setStatusFilter("enabled")}
                    >
                      <span>Enabled</span>
                      <span className="gcount">{stats.enabled}</span>
                    </button>
                    <button
                      role="tab"
                      aria-selected={statusFilter === "disabled"}
                      className={"gchip" + (statusFilter === "disabled" ? " on" : "")}
                      onClick={() => setStatusFilter("disabled")}
                    >
                      <span>Disabled</span>
                      <span className="gcount">{stats.disabled}</span>
                    </button>
                    {stats.deps > 0 && (
                      <button
                        role="tab"
                        aria-selected={statusFilter === "deps"}
                        className={"gchip" + (statusFilter === "deps" ? " on" : "")}
                        onClick={() => setStatusFilter("deps")}
                      >
                        <span>Dependencies</span>
                        <span className="gcount">{stats.deps}</span>
                      </button>
                    )}
                  </div>
                )}

                {showBoost && inst && <Booster instId={inst.id} running={running} onDone={() => void refresh()} />}

                {updates && updates.length > 0 && (
                  <div className="card" style={{ marginBottom: 8 }}>
                    <div className="row" style={{ marginBottom: 6 }}>
                      <strong>{updates.length} update{updates.length === 1 ? "" : "s"} available</strong>
                      <div className="spacer" />
                      <button className="btn primary" onClick={updateAll} disabled={working || running}>
                        Update all
                      </button>
                    </div>
                    {updates.map((u) => (
                      <div key={u.filename} className="li">
                        <div className="grow">
                          {u.title} <span className="muted">{u.fromVersion || "?"} → {u.toVersion}</span>
                        </div>
                        <button className="btn" onClick={() => applyUpdate(u)} disabled={working || running}>
                          Update
                        </button>
                      </div>
                    ))}
                  </div>
                )}

                <div className="modlist">
                  {loading && <div className="empty">Reading mods folder…</div>}
                  {!loading && shown.length === 0 && (
                    <div className="empty">
                      {mods.length === 0 ? (
                        <>
                          <h3>No mods yet</h3>
                          Add the FPS boost pack above, or open Browse Mods to install mods in one click. Required
                          dependencies such as Fabric API come along automatically.
                        </>
                      ) : (
                        <>
                          No installed mod matches the current filter.
                          <div style={{ marginTop: 10 }}>
                            <button
                              className="btn"
                              onClick={() => {
                                setFilter("");
                                setStatusFilter("all");
                              }}
                            >
                              Clear filters
                            </button>
                          </div>
                        </>
                      )}
                    </div>
                  )}
                  {shown.map((m) => (
                    <div key={m.filename} className={"modrow" + (m.enabled ? " on" : " off")}>
                      <MrIcon url={m.iconUrl} title={m.title} size={32} />
                      <div className="mod-info">
                        <div className="mptitle">
                          <span>{m.title}</span>
                          {m.versionNumber && <span className="tag ver">{m.versionNumber}</span>}
                          {!m.explicit && <span className="tag dep">dependency</span>}
                        </div>
                        <div className="mpsum">
                          {m.filename} · {fmtSize(m.size)}
                        </div>
                      </div>
                      <span className={"mod-state-pill " + (m.enabled ? "on" : "off")}>
                        {m.enabled ? "ON" : "OFF"}
                      </span>
                      <button
                        className={"toggle" + (m.enabled ? " on" : "")}
                        onClick={() => toggle(m)}
                        disabled={working || running}
                        aria-pressed={m.enabled}
                        title={m.enabled ? "Enabled. Click to disable" : "Disabled. Click to enable"}
                      />
                      <button
                        className="btn ghost icon-only"
                        onClick={() => remove(m)}
                        disabled={working || running}
                        title="Remove"
                        aria-label={`Remove ${m.title}`}
                      >
                        <Icon name="trash" />
                      </button>
                    </div>
                  ))}
                </div>
              </div>
            )}

            {tab === "browse" && (
              <div className="mbody">
                <div className="row wrap" style={{ marginBottom: 10 }}>
                  <div className="view-switch" role="group" aria-label="Mod source">
                    <button
                      className={"view-btn" + (source === "modrinth" ? " on" : "")}
                      onClick={() => {
                        setSource("modrinth");
                        setSearchError(null);
                        setHits([]);
                      }}
                    >
                      Modrinth
                    </button>
                    <button
                      className={"view-btn" + (source === "curseforge" ? " on" : "")}
                      onClick={() => {
                        setSource("curseforge");
                        setSearchError(null);
                        setHits([]);
                      }}
                    >
                      CurseForge
                    </button>
                  </div>
                  <div className="searchbox" style={{ flex: 1, minWidth: 180 }}>
                    <Icon name="search" />
                    <input
                      type="text"
                      placeholder={`Search ${source === "curseforge" ? "CurseForge" : "Modrinth"} mods for ${inst.mcVersion} (${inst.loader})`}
                      value={query}
                      onChange={(e) => setQuery(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") void search(0);
                      }}
                      autoFocus
                    />
                  </div>
                  <button
                    type="button"
                    className="btn primary"
                    onClick={() => void search(0)}
                    disabled={searching}
                    aria-label="Search mods"
                  >
                    <Icon name="search" /> {searching ? "Searching…" : "Search"}
                  </button>
                  <select value={sort} onChange={(e) => setSort(e.target.value)} aria-label="Sort search results">
                    <option value="relevance">Relevance</option>
                    <option value="downloads">Downloads</option>
                    <option value="follows">Followers</option>
                    <option value="updated">Recently updated</option>
                    <option value="newest">Newest</option>
                  </select>
                </div>
                <div className="modlist">
                  {searchError && (
                    <div className="empty">
                      <h3>Could not reach {source === "curseforge" ? "CurseForge" : "Modrinth"}</h3>
                      {searchError}
                    </div>
                  )}
                  {!searchError &&
                    hits.map((h) => {
                      const have =
                        installedIds.has(h.projectId) ||
                        installedIds.has("cf:" + h.projectId) ||
                        installedKeys.has(normModKey(h.title)) ||
                        installedKeys.has(normModKey(h.slug));
                      return (
                        <div key={h.projectId} className="modrow">
                          <MrIcon url={h.iconUrl} title={h.title} size={36} />
                          <div className="mod-info">
                            <div className="mptitle">
                              <span>{h.title}</span>
                              <span className="muted" style={{ fontWeight: 500, fontSize: 12 }}>
                                by {h.author}
                              </span>
                              {have && <span className="tag dep">installed</span>}
                            </div>
                            <div className="mpsum">{h.description}</div>
                          </div>
                          <div className="mpstat">
                            <Icon name="download" /> {compact(h.downloads)}
                          </div>
                          <button
                            className={"btn" + (have ? "" : " primary")}
                            disabled={have || working || running}
                            onClick={() => askInstall(h)}
                          >
                            {have ? "Installed" : busy === "plan:" + h.projectId ? "…" : "Install"}
                          </button>
                        </div>
                      );
                    })}
                  {!searchError && !searching && hits.length === 0 && <div className="empty">No mods found.</div>}
                  {searching && <div className="empty">Searching…</div>}
                  {!searchError && !searching && hits.length < total && (
                    <div style={{ padding: 10, textAlign: "center" }}>
                      <button className="btn" onClick={() => search(hits.length)}>
                        Load more ({hits.length} of {total})
                      </button>
                    </div>
                  )}
                </div>
              </div>
            )}
          </>
        )}

        {plan && (
          <div className="confirm">
            <div className="confirmbox">
              <strong>Install {plan.hit.title}?</strong>
              <div className="muted" style={{ margin: "4px 0 6px" }}>
                It needs these required mods, which will be installed too:
              </div>
              <ul>
                {plan.items.map((p) => (
                  <li key={p.projectId}>
                    {p.title} <span className="muted">{p.versionNumber}</span>
                    {p.isDependency ? <span className="tag dep">dependency</span> : null}
                  </li>
                ))}
              </ul>
              <div className="row" style={{ justifyContent: "flex-end" }}>
                <button className="btn" onClick={() => setPlan(null)}>
                  Cancel
                </button>
                <button className="btn primary" onClick={confirmInstall}>
                  Install {plan.items.length} mods
                </button>
              </div>
            </div>
          </div>
        )}

        <div className="mfoot">
          <button
            className="btn"
            onClick={() => api.openInstanceSubfolder(inst.id, "mods").catch((e) => toast(errText(e), "error"))}
          >
            <Icon name="folder" /> Open mods folder
          </button>
          <div className="spacer" />
          <button className="btn" onClick={closeModal}>
            Close
          </button>
        </div>
      </div>
    </div>
  );
}
