import { useEffect, useState } from "react";
import { ScanModal } from "./modals/ScanModal";
import { MapsModal } from "./modals/MapsModal";
import { UpdateBanner, useUpdate } from "./components/UpdateBanner";
import { useApp } from "./store/app";
import { Icon } from "./components/Icon";
import { Rail } from "./components/Rail";
import { Home } from "./components/Home";
import { FpsPage } from "./components/FpsPage";
import { InstancesPage } from "./components/InstancesPage";
import { ServersPage } from "./components/ServersPage";
import { JavaPage } from "./components/JavaPage";
import { SettingsPage } from "./components/SettingsPage";
import { StatusBar } from "./components/StatusBar";
import { Toasts } from "./components/Toasts";
import { NewInstanceModal } from "./modals/NewInstanceModal";
import { EditInstanceModal } from "./modals/EditInstanceModal";
import { ModsModal } from "./modals/ModsModal";
import { LogsModal } from "./modals/LogsModal";
import { StoragePrompt } from "./components/Storage";
import { CommandPalette } from "./components/CommandPalette";
import { api, StorageInfo } from "./lib/api";

function readableOn(hex: string): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex);
  if (!m) return "#06240f";
  const n = parseInt(m[1], 16);
  const lum = (0.299 * ((n >> 16) & 255) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255)) / 255;
  return lum > 0.55 ? "#0b0b0b" : "#ffffff";
}

export default function App() {
  const ready = useApp((s) => s.ready);
  const page = useApp((s) => s.page);
  const modal = useApp((s) => s.modal);
  const settings = useApp((s) => s.settings);
  const init = useApp((s) => s.init);

  const [firstRun, setFirstRun] = useState<StorageInfo | null>(null);
  const [cmdOpen, setCmdOpen] = useState(false);
  const [visited, setVisited] = useState<Record<string, boolean>>({ home: true });
  const [isMobile, setIsMobile] = useState(() =>
    typeof window !== "undefined" ? window.matchMedia("(max-width: 760px)").matches : false,
  );
  const toast = useApp((s) => s.toast);
  const upd = useUpdate();

  useEffect(() => {
    const mq = window.matchMedia("(max-width: 760px)");
    const onChange = () => setIsMobile(mq.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  useEffect(() => {
    setVisited((v) => (v[page] ? v : { ...v, [page]: true }));
  }, [page]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setCmdOpen((v) => !v);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  useEffect(() => {
    void init();
    api
      .storageInfo()
      .then((i) => {
        if (i.firstRun) setFirstRun(i);
        else if (i.warning) toast(i.warning, "error");
      })
      .catch(() => undefined);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [init]);

  useEffect(() => {
    const el = document.documentElement;
    el.dataset.theme = "sm-glass";
    el.dataset.density = settings.gridDensity;
    el.dataset.lite = String(settings.liteMode);
    el.style.setProperty("--accent", "#38bdf8");
    el.style.setProperty("--accent-ink", "#041826");
  }, [settings]);

  if (!ready) return <div className="app" />;

  const onContextMenu = (e: React.MouseEvent<HTMLDivElement>) => {
    const el = e.target as HTMLElement | null;
    if (el && (el.closest("input, textarea, select, [contenteditable='true']") || window.getSelection()?.toString())) {
      return;
    }
    e.preventDefault();
  };

  return (
    <div className="app" onContextMenu={onContextMenu}>
      <Rail onOpenCmd={() => setCmdOpen(true)} />
      <div className="appcol">
        <header className="gnav-mini">
          <div className="gnav-mini-left">
            <span className="gnav-brand-name">SM CRAFT</span>
            <span className="gnav-ver-pill">CLIENT 1.7.6</span>
          </div>
          <div className="gnav-sp" />
          <button className="gnav-cmd" onClick={() => setCmdOpen(true)} title="Quick Commander (Ctrl+K)">
            <Icon name="search" />
            <span>Quick Command</span>
            <kbd>Ctrl+K</kbd>
          </button>
        </header>
        <UpdateBanner info={upd.info} />
      <div className="main-host">
        {(isMobile ? page === "home" : visited.home) && <div className={"main" + (page === "home" ? " tab-on" : " tab-off")}><Home /></div>}
        {(isMobile ? page === "fps" : visited.fps) && <div className={"main" + (page === "fps" ? " tab-on" : " tab-off")}><FpsPage /></div>}
        {(isMobile ? page === "instances" : visited.instances) && <div className={"main instances-main" + (page === "instances" ? " tab-on" : " tab-off")}><InstancesPage /></div>}
        {(isMobile ? page === "servers" : visited.servers) && <div className={"main servers-main" + (page === "servers" ? " tab-on" : " tab-off")}><ServersPage /></div>}
        {(isMobile ? page === "java" : visited.java) && <div className={"main" + (page === "java" ? " tab-on" : " tab-off")}><JavaPage /></div>}
        {(isMobile ? page === "settings" : visited.settings) && <div className={"main" + (page === "settings" ? " tab-on" : " tab-off")}><SettingsPage /></div>}
      </div>
      <StatusBar />
      </div>
      {modal === "new" && <NewInstanceModal />}
      {modal === "edit" && <EditInstanceModal />}
      {modal === "mods" && <ModsModal />}
      {modal === "logs" && <LogsModal />}
      {modal === "scan" && <ScanModal />}
      {modal === "maps" && <MapsModal />}
      {firstRun && <StoragePrompt info={firstRun} onClose={() => setFirstRun(null)} />}
      <CommandPalette open={cmdOpen} onClose={() => setCmdOpen(false)} />
      <Toasts />
    </div>
  );
}
