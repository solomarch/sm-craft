import { fmtEta, progressPct } from "../lib/format";
import { ACTIVE_STATES, useApp } from "../store/app";

export function StatusBar() {
  const progress = useApp((s) => s.progress);
  const etas = useApp((s) => s.eta);
  const states = useApp((s) => s.states);
  const instances = useApp((s) => s.instances);
  const page = useApp((s) => s.page);
  const setPage = useApp((s) => s.setPage);
  const select = useApp((s) => s.select);
  const toggleConsole = useApp((s) => s.toggleConsole);

  const entry = Object.values(progress)[0];
  const activeState = Object.values(states).find((s) => ACTIVE_STATES.includes(s.state));
  const failedState = Object.values(states).find((s) => s.state === "error" || s.state === "crashed");
  const runningCount = Object.values(states).filter((s) => s.state === "running").length;
  const busyCount = Object.values(states).filter((s) => ACTIVE_STATES.includes(s.state)).length;
  const pct = progressPct(entry);
  const eta = entry ? fmtEta(etas[entry.task]) : "";
  const name = entry ? instances.find((i) => i.id === entry.task)?.name ?? (entry.task === "storage" ? "Storage" : "Java") : "";
  const focusId = entry && instances.some((i) => i.id === entry.task)
    ? entry.task
    : activeState?.instanceId ?? failedState?.instanceId ?? null;

  const openConsoleFor = () => {
    if (focusId) select(focusId);
    toggleConsole(true);
    if (page !== "instances") setPage("instances");
  };

  const dotClass = failedState && !busyCount
    ? "statusbar-dot err"
    : runningCount > 0
      ? "statusbar-dot ok"
      : busyCount > 0
        ? "statusbar-dot busy"
        : "statusbar-dot";

  return (
    <div className="statusbar">
      <i className={dotClass} aria-hidden="true" />
      {entry ? (
        <>
          <span>
            {name}: {entry.stage}
          </span>
          {pct !== null && (
            <div className="bar">
              <i style={{ width: pct + "%" }} />
            </div>
          )}
          {pct !== null && <span>{pct}%</span>}
          {eta && <span className="muted">· {eta} (this step)</span>}
        </>
      ) : busyCount > 0 ? (
        <span>{runningCount > 0 ? `${runningCount} game running` : activeState?.detail || "Starting…"}</span>
      ) : failedState ? (
        <span className="statusbar-err">{failedState.detail || "Launch failed"}</span>
      ) : (
        <span>Ready</span>
      )}
      {focusId && (busyCount > 0 || failedState) && (
        <button className="status-action" type="button" onClick={openConsoleFor}>
          View Console
        </button>
      )}
      <div className="spacer" />
      <span>{instances.length} instance{instances.length === 1 ? "" : "s"}</span>
    </div>
  );
}
