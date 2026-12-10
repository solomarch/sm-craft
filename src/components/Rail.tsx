import { useApp, Page } from "../store/app";
import { Icon } from "./Icon";

const NAV: { id: Page; label: string; icon: string }[] = [
  { id: "home", label: "Play", icon: "play" },
  { id: "fps", label: "FPS Lab", icon: "bolt" },
  { id: "instances", label: "Instances", icon: "grid" },
  { id: "servers", label: "Servers", icon: "server" },
  { id: "java", label: "Java", icon: "coffee" },
  { id: "settings", label: "Settings", icon: "sliders" },
];

export function Rail({ onOpenCmd }: { onOpenCmd: () => void }) {
  const page = useApp((s) => s.page);
  const setPage = useApp((s) => s.setPage);
  const openModal = useApp((s) => s.openModal);
  const accounts = useApp((s) => s.accounts);
  const active = accounts.accounts.find((a) => a.id === accounts.active) ?? accounts.accounts[0];

  return (
    <aside className="lrail" aria-label="Primary launcher dock">
      <button className="lrail-brand" onClick={() => setPage("home")} title="SM Craft Home">
        <img className="rail-logo" src="/logo.svg" alt="SM Craft" draggable={false} />
      </button>

      <nav className="lrail-nav" aria-label="Primary navigation">
        {NAV.map((n) => (
          <button
            key={n.id}
            className={"lrail-btn" + (page === n.id ? " on" : "")}
            onClick={() => setPage(n.id)}
            title={n.label}
            aria-label={n.label}
          >
            <Icon name={n.icon} />
            <span>{n.label}</span>
          </button>
        ))}
      </nav>

      <div className="lrail-sp" />

      <div className="lrail-foot">
        <button className="lrail-iconbtn" onClick={onOpenCmd} title="Quick Command (Ctrl+K)" aria-label="Quick Command">
          <Icon name="search" />
        </button>

        <button className="lrail-iconbtn primary" onClick={() => openModal("new")} title="Create Profile" aria-label="Create Profile">
          <Icon name="plus" />
        </button>

        <button
          className="rail-avatar"
          onClick={() => setPage("settings")}
          title={active ? `Account: ${active.username}` : "Add Account"}
        >
          {active ? active.username.slice(0, 1).toUpperCase() : "+"}
        </button>
      </div>
    </aside>
  );
}
