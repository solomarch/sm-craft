import { useEffect, useMemo, useRef, useState } from "react";
import { api, DayPlay, errText, NewsItem, SearchHit, Shot, SkinInfo } from "../lib/api";
import { loaderLabel } from "../lib/format";
import { isActive, useApp } from "../store/app";
import { Icon } from "./Icon";
import { SkinFigure } from "./SkinFigure";

function dur(secs: number): string {
  const m = Math.floor(secs / 60);
  if (m < 1) return secs > 0 ? "<1 min" : "0 min";
  const h = Math.floor(m / 60);
  return h > 0 ? `${h} h ${String(m % 60).padStart(2, "0")} m` : `${m} min`;
}

function ago(ts: number | null | undefined): string {
  if (!ts) return "never played";
  const d = Math.floor((Date.now() / 1000 - ts) / 60);
  if (d < 2) return "just now";
  if (d < 60) return `${d} min ago`;
  if (d < 60 * 24) return `${Math.floor(d / 60)} h ago`;
  return `${Math.floor(d / 1440)} d ago`;
}

function fmtRamGb(mb: number): string {
  return `${Math.round((mb / 1024) * 100) / 100} GB`;
}

const DAYS = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];

const FEATURED_WORLDS = [
  { src: "/screenshots/shot-01.webp", title: "Alpine Ridge" },
  { src: "/screenshots/shot-03.webp", title: "Lantern Harbor" },
  { src: "/screenshots/shot-05.webp", title: "Obsidian Valley" },
  { src: "/screenshots/shot-06.webp", title: "Mossy Citadel" },
];

function skinKey(accountId: string) {
  return "smcraft.skin." + accountId;
}

function readCustomSkin(accountId: string): SkinInfo | null {
  try {
    const raw = localStorage.getItem(skinKey(accountId));
    return raw ? (JSON.parse(raw) as SkinInfo) : null;
  } catch {
    return null;
  }
}

export function Home() {
  const instances = useApp((s) => s.instances);
  const accounts = useApp((s) => s.accounts);
  const states = useApp((s) => s.states);
  const launch = useApp((s) => s.launch);
  const kill = useApp((s) => s.kill);
  const select = useApp((s) => s.select);
  const setPage = useApp((s) => s.setPage);
  const openModal = useApp((s) => s.openModal);
  const toast = useApp((s) => s.toast);

  const sorted = useMemo(() => [...instances].sort((a, b) => (b.lastPlayed ?? 0) - (a.lastPlayed ?? 0)), [instances]);
  const [selId, setSelId] = useState<string | null>(null);
  const [sceneIdx, setSceneIdx] = useState(0);
  const cur = sorted.find((i) => i.id === selId) ?? sorted[0];
  const running = cur ? isActive(states, cur.id) : false;

  const account = accounts.accounts.find((a) => a.id === accounts.active) ?? accounts.accounts[0];
  const [skin, setSkin] = useState<SkinInfo>({ dataUrl: "", slim: false });
  const fileRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!account) return;
    const custom = readCustomSkin(account.id);
    if (custom) {
      setSkin(custom);
      return;
    }
    setSkin({ dataUrl: "", slim: false });
    let live = true;
    api
      .accountSkin(account.uuid, account.kind)
      .then((s) => {
        if (live && s && typeof s.dataUrl === "string") setSkin(s);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [account?.id]); // eslint-disable-line react-hooks/exhaustive-deps

  const pickSkin = (f: File | undefined) => {
    if (!f || !account) return;
    if (f.size > 400_000) {
      toast("That skin file is too large", "error");
      return;
    }
    const r = new FileReader();
    r.onload = () => {
      const info: SkinInfo = { dataUrl: String(r.result), slim: false };
      const img = new Image();
      img.onload = () => {
        if (img.width !== 64 || (img.height !== 64 && img.height !== 32)) {
          toast("A skin image must be 64x64 (or 64x32) pixels", "error");
          return;
        }
        try {
          localStorage.setItem(skinKey(account.id), JSON.stringify(info));
        } catch {
          /* ignore */
        }
        setSkin(info);
      };
      img.src = info.dataUrl;
    };
    r.readAsDataURL(f);
  };

  const resetSkin = () => {
    if (!account) return;
    try {
      localStorage.removeItem(skinKey(account.id));
    } catch {
      /* ignore */
    }
    setSkin({ dataUrl: "", slim: false });
    api
      .accountSkin(account.uuid, account.kind)
      .then((s) => {
        if (s && typeof s.dataUrl === "string") setSkin(s);
      })
      .catch(() => undefined);
  };

  const [week, setWeek] = useState<DayPlay[]>([]);
  const [news, setNews] = useState<NewsItem[] | null>(null);
  const [packs, setPacks] = useState<SearchHit[] | null>(null);
  const [shots, setShots] = useState<Shot[]>([]);
  const [shotUrls, setShotUrls] = useState<Record<string, string>>({});
  const [previewShot, setPreviewShot] = useState<{ src: string; title: string } | null>(null);
  const [installing, setInstalling] = useState<string | null>(null);

  useEffect(() => {
    if (!previewShot) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setPreviewShot(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [previewShot]);

  useEffect(() => {
    api.playtimeWeek().then((w) => setWeek(Array.isArray(w) ? w : [])).catch(() => undefined);
    api.minecraftNews().then((n) => setNews(Array.isArray(n) ? n : [])).catch(() => setNews([]));
    api
      .modrinthSearch({ query: "", projectType: "modpack", mcVersion: null, loader: null, categories: [], sort: "downloads", offset: 0, limit: 4 })
      .then((r) => setPacks(Array.isArray(r?.hits) ? r.hits : []))
      .catch(() => setPacks([]));
    api
      .listScreenshots()
      .then(async (list) => {
        const items = Array.isArray(list) ? list : [];
        setShots(items);
        for (const s of items) {
          try {
            const url = await api.readScreenshot(s.path);
            setShotUrls((m) => ({ ...m, [s.path]: url }));
          } catch {
            /* skip unreadable screenshot */
          }
        }
      })
      .catch(() => undefined);
  }, []);

  const weekTotal = week.reduce((a, d) => a + d.secs, 0);
  const maxDay = Math.max(1, ...week.map((d) => d.secs));

  const installPack = async (h: SearchHit) => {
    setInstalling(h.projectId);
    toast(`Installing ${h.title}… this can take a minute`);
    try {
      const inst = await api.installModpack(h.projectId, null, null, "Modpacks");
      await useApp.getState().adoptInstance(inst);
      toast(`${h.title} installed`);
    } catch (e) {
      toast(errText(e), "error");
    } finally {
      setInstalling(null);
    }
  };

  const play = () => {
    if (!cur) return;
    void launch(cur.id);
    setPage("instances");
  };

  const backdrop = FEATURED_WORLDS[sceneIdx % FEATURED_WORLDS.length];

  return (
    <div className="page home gamehub">
      <input ref={fileRef} type="file" accept="image/png" hidden onChange={(e) => pickSkin(e.target.files?.[0])} />

      {/* Full-Bleed Client Launch Stage (Lunar / Doki / FastClient layout) */}
      <section className="client-hero">
        <img className="client-hero-bg" src={backdrop.src} alt="" aria-hidden="true" />
        <div className="client-hero-scrim" />

        <button
          className="scene-cycle"
          type="button"
          onClick={() => setSceneIdx((n) => (n + 1) % FEATURED_WORLDS.length)}
          title="Switch hero backdrop"
        >
          {backdrop.title}
        </button>

        <div className="hero-cmd">
          <div className="stage-badges">
            <span className={"stage-pill" + (running ? " live" : "")}>
              <i />
              {running ? "IN GAME" : cur ? "CLIENT READY" : "WELCOME"}
            </span>
            {cur && <span className="stage-chip">{loaderLabel(cur)}</span>}
            {cur && <span className="stage-chip">{fmtRamGb(cur.maxRamMb)} RAM</span>}
            <span className="stage-chip">Right Shift HUD</span>
          </div>

          <h1 className="hero-title">{cur ? cur.name : "SM Craft Client"}</h1>
          <p className="hero-sub">
            {cur
              ? `Minecraft ${cur.mcVersion} · Last played ${ago(cur.lastPlayed)} · Pure client HUD & external root FPS tuning.`
              : "Pick any version, fetch Java automatically, allocate custom RAM, and launch in one click."}
          </p>

          <div className="launch-cluster">
            {cur ? (
              running ? (
                <button className="launch-cta stop" onClick={() => kill(cur.id)}>
                  <Icon name="stop" />
                  <span>STOP GAME</span>
                </button>
              ) : (
                <button className="launch-cta" onClick={play}>
                  <Icon name="play" />
                  <span>LAUNCH GAME</span>
                </button>
              )
            ) : (
              <button className="launch-cta" onClick={() => openModal("new")}>
                <Icon name="plus" />
                <span>CREATE PROFILE</span>
              </button>
            )}

            {sorted.length > 0 && (
              <select
                className="dock-select"
                value={cur?.id}
                onChange={(e) => {
                  setSelId(e.target.value);
                  select(e.target.value);
                }}
                aria-label="Select game profile"
              >
                {sorted.map((i) => (
                  <option key={i.id} value={i.id}>
                    {i.name} · {i.mcVersion}
                  </option>
                ))}
              </select>
            )}
          </div>

          <div className="dock-actions">
            <button
              className="dock-pill"
              onClick={() => {
                if (cur) select(cur.id);
                setPage("fps");
              }}
            >
              <Icon name="bolt" /> FPS &amp; RAM Lab
            </button>
            <button
              className="dock-pill"
              disabled={!cur}
              onClick={() => {
                if (!cur) return;
                select(cur.id);
                openModal("mods");
              }}
            >
              <Icon name="puzzle" /> Mods
            </button>
            <button
              className="dock-pill"
              onClick={() => {
                setPage("instances");
                openModal("scan");
              }}
            >
              <Icon name="refresh" /> Import Launchers
            </button>
            <button
              className="dock-pill"
              disabled={!cur}
              onClick={() => cur && api.openInstanceFolder(cur.id).catch((e) => toast(errText(e), "error"))}
            >
              <Icon name="folder" /> Folder
            </button>
          </div>
        </div>

        <div className="hero-avatar-card">
          <div className="avatar-head">
            <span className="nametag">{account ? account.username : "Offline"}</span>
            <span className="avatar-kind">{account?.kind === "microsoft" ? "MSA" : "LOCAL"}</span>
          </div>

          <div className="figwrap">
            <SkinFigure dataUrl={skin.dataUrl} slim={skin.slim} />
          </div>

          <div className="hh-ctl">
            <button onClick={() => (account ? fileRef.current?.click() : setPage("settings"))}>
              {account ? "Change Skin" : "Sign In"}
            </button>
            {account && readCustomSkin(account.id) && <button onClick={resetSkin}>Reset</button>}
          </div>

          <div className="stage-stats">
            <div className="stat-glass">
              <b>{dur(weekTotal)}</b>
              <span>This Week</span>
            </div>
            <div className="stat-glass">
              <b>{cur ? dur(cur.playTimeSecs) : "0 min"}</b>
              <span>Profile</span>
            </div>
          </div>
        </div>
      </section>

      {/* Quick Profile Switcher */}
      <div className="hsec">
        <span>Profiles</span>
        <button onClick={() => setPage("instances")}>Manage All</button>
      </div>
      <div className="igrid game-profiles">
        {sorted.slice(0, 4).map((i, idx) => {
          const active = isActive(states, i.id);
          const worldArt = FEATURED_WORLDS[idx % FEATURED_WORLDS.length].src;
          return (
            <div
              key={i.id}
              className={"prof-card" + (cur?.id === i.id ? " is-sel" : "")}
              role="button"
              tabIndex={0}
              onClick={() => {
                setSelId(i.id);
                select(i.id);
              }}
              onDoubleClick={() => {
                void launch(i.id);
                setPage("instances");
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  setSelId(i.id);
                  select(i.id);
                }
              }}
            >
              <img className="prof-bg" src={worldArt} alt="" aria-hidden="true" />
              <div className="prof-overlay" />
              <div className="prof-top">
                <span className="prof-tag">{loaderLabel(i)}</span>
                {active && <span className="live">RUNNING</span>}
              </div>
              <div className="prof-foot">
                <div>
                  <b>{i.name}</b>
                  <small>
                    {i.mcVersion} · {fmtRamGb(i.maxRamMb)} · {ago(i.lastPlayed)}
                  </small>
                </div>
                <button
                  className="prof-play"
                  type="button"
                  title={active ? `Stop ${i.name}` : `Launch ${i.name}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    if (active) void kill(i.id);
                    else {
                      void launch(i.id);
                      setPage("instances");
                    }
                  }}
                >
                  <Icon name={active ? "stop" : "play"} />
                </button>
              </div>
            </div>
          );
        })}
        <button className="icard add prof-add" onClick={() => openModal("new")}>
          <Icon name="plus" />
          <span>New Profile</span>
        </button>
      </div>

      {/* Balanced Telemetry & Discovery Bento */}
      <div className="two">
        <div className="hpanel">
          <div className="phead">
            PLAYTIME <span>7 days · {dur(weekTotal)}</span>
          </div>
          <div className="chart">
            {week.map((d, i) => (
              <div
                key={d.date}
                className={i === week.length - 1 ? "t" : ""}
                style={{ height: `${Math.max(4, (d.secs / maxDay) * 100)}%` }}
                title={dur(d.secs)}
              />
            ))}
          </div>
          <div className="cl">
            {week.map((d) => (
              <span key={d.date}>{DAYS[new Date(d.date + "T12:00:00").getDay()]}</span>
            ))}
          </div>
        </div>

        <div className="hpanel">
          <div className="phead">MINECRAFT NEWS</div>
          {news === null ? (
            <div className="hmuted">Loading…</div>
          ) : news.length === 0 ? (
            <div className="hmuted">Can't load the news right now.</div>
          ) : (
            <div className="news-list">
              {news.map((n) => (
                <div className="nrow" key={n.title + n.date}>
                  <span className="tag">{n.kind || "Patch notes"}</span>
                  <b className="grow">{n.title}</b>
                  <small>
                    {[n.version && !n.title.includes(n.version) ? n.version : "", n.date && new Date(n.date).toLocaleDateString()]
                      .filter(Boolean)
                      .join(" · ")}
                  </small>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>

      <div className="hsec">
        <span>Popular Modpacks</span>
        <span className="hsec-sub">One-click Modrinth install</span>
      </div>
      <div className="hpanel">
        {packs === null ? (
          <div className="hmuted">Loading…</div>
        ) : packs.length === 0 ? (
          <div className="hmuted">Can't reach Modrinth right now.</div>
        ) : (
          packs.map((h) => (
            <div className="prow" key={h.projectId}>
              {h.iconUrl ? <img className="prow-ico" src={h.iconUrl} alt="" /> : <div className="prow-ico fallback">MP</div>}
              <div className="prow-copy">
                <b>{h.title}</b>
                <small>
                  Modrinth · {Intl.NumberFormat("en", { notation: "compact" }).format(h.downloads)} downloads
                </small>
              </div>
              <button className="smallbtn" disabled={installing !== null} onClick={() => installPack(h)}>
                {installing === h.projectId ? "INSTALLING…" : "INSTALL"}
              </button>
            </div>
          ))
        )}
      </div>

      <div className="hsec">
        <span>{shots.length === 0 ? "Featured Worlds" : "Screenshots"}</span>
        {shots.length === 0 && <span className="hsec-sub">In-game F2 screenshots also appear here</span>}
      </div>
      {shots.length === 0 ? (
        <div className="shotgrid featured">
          {FEATURED_WORLDS.map((w) => (
            <button
              key={w.src}
              type="button"
              className="shotcard"
              onClick={() => setPreviewShot(w)}
              title={`Preview ${w.title}`}
            >
              <img src={w.src} alt={w.title} loading="lazy" />
              <span className="shotcap">
                <b>{w.title}</b>
                <small>Preview</small>
              </span>
            </button>
          ))}
        </div>
      ) : (
        <div className="shotgrid">
          {shots.map((s) =>
            shotUrls[s.path] ? (
              <button
                key={s.path}
                type="button"
                className="shotcard"
                onClick={() => setPreviewShot({ src: shotUrls[s.path], title: s.name })}
                title={s.name}
              >
                <img src={shotUrls[s.path]} alt={s.name} />
                <span className="shotcap">
                  <b>{s.name}</b>
                </span>
              </button>
            ) : (
              <div key={s.path} className="shotph" />
            ),
          )}
        </div>
      )}

      {previewShot && (
        <div className="overlay" onClick={() => setPreviewShot(null)}>
          <div className="modal shotmodal" onClick={(e) => e.stopPropagation()}>
            <div className="mhead">
              <b>{previewShot.title}</b>
              <button className="btn ghost" onClick={() => setPreviewShot(null)} aria-label="Close">
                <Icon name="x" />
              </button>
            </div>
            <div className="shotmodal-body">
              <img src={previewShot.src} alt={previewShot.title} />
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
