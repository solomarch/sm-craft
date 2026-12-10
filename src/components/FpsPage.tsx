import { useCallback, useEffect, useState } from "react";
import { api, errText, SystemReport } from "../lib/api";
import { loaderLabel } from "../lib/format";
import { isActive, useApp } from "../store/app";
import { Booster } from "./Booster";
import { Icon } from "./Icon";
import { RamControl } from "./RamControl";

export function FpsPage() {
  const instances = useApp((s) => s.instances);
  const selectedId = useApp((s) => s.selectedId);
  const select = useApp((s) => s.select);
  const saveInstance = useApp((s) => s.saveInstance);
  const saveSettings = useApp((s) => s.saveSettings);
  const states = useApp((s) => s.states);
  const setPage = useApp((s) => s.setPage);
  const openModal = useApp((s) => s.openModal);
  const toast = useApp((s) => s.toast);

  const [report, setReport] = useState<SystemReport | null>(null);
  const [scanning, setScanning] = useState(false);

  const cur = instances.find((i) => i.id === selectedId) ?? instances[0];
  const running = cur ? isActive(states, cur.id) : false;

  const scan = useCallback(async () => {
    setScanning(true);
    try {
      setReport(await api.systemScan());
    } catch (e) {
      toast(errText(e), "error");
    } finally {
      setScanning(false);
    }
  }, [toast]);

  useEffect(() => {
    void scan();
  }, [scan]);

  return (
    <div className="page fps-page">
      <div className="page-head">
        <div>
          <h2>FPS &amp; Performance Lab</h2>
          <p className="muted">
            All FPS tuning lives here at the launcher root — the in-game client stays pure HUD &amp; PvP visuals with zero frame-time overhead.
          </p>
        </div>
        <div className="row">
          <button className="btn" onClick={() => void scan()} disabled={scanning}>
            <Icon name="refresh" /> {scanning ? "Scanning…" : "Rescan Hardware"}
          </button>
          <button className="btn" onClick={() => setPage("java")}>
            <Icon name="coffee" /> Java Runtimes
          </button>
        </div>
      </div>

      {/* Hardware Telemetry */}
      <div className="card">
        <div className="row" style={{ justifyContent: "space-between", marginBottom: 8 }}>
          <h3 style={{ margin: 0 }}>
            <Icon name="server" /> System &amp; OpenGL Telemetry
          </h3>
          {report && (
            <span className="pill">
              {report.hardware.discreteGpu ? "Discrete GPU Detected" : "Integrated Graphics"}
            </span>
          )}
        </div>

        {!report ? (
          <div className="muted">Inspecting CPU, RAM, GPU, and OpenGL driver…</div>
        ) : (
          <>
            <div className="fps-hw-grid">
              <div className="fps-hw-item">
                <span>GPU / Renderer</span>
                <b>{report.hardware.gpu || "Not detected"}</b>
                {report.graphicsDrivers && <small>{report.graphicsDrivers}</small>}
              </div>
              <div className="fps-hw-item">
                <span>Processor</span>
                <b>{report.processor || report.architecture}</b>
                <small>
                  {report.physicalCores || "?"} cores · {report.hardware.threads} threads ({report.architecture})
                </small>
              </div>
              <div className="fps-hw-item">
                <span>Memory</span>
                <b>{report.hardware.ramMb ? `${Math.round(report.hardware.ramMb / 1024)} GB Total` : "Unknown"}</b>
                <small>{report.availableRamMb ? `${Math.round(report.availableRamMb / 1024)} GB free right now` : report.os}</small>
              </div>
              <div className="fps-hw-item">
                <span>Operating System &amp; Disk</span>
                <b>{report.os}</b>
                <small>{report.freeDiskMb != null ? `${Math.round(report.freeDiskMb / 1024)} GB disk free` : "Disk info unavailable"}</small>
              </div>
            </div>

            {report.diagnoses.length > 0 && (
              <div className="fps-diag-list">
                {report.diagnoses.map((d, idx) => (
                  <div className="fps-diag" key={idx}>
                    {d}
                  </div>
                ))}
              </div>
            )}
          </>
        )}
      </div>

      {/* Instance Target + Root Booster */}
      <div className="card">
        <div className="row" style={{ justifyContent: "space-between", marginBottom: 10 }}>
          <div>
            <h3 style={{ margin: 0 }}>
              <Icon name="bolt" /> Target Profile
            </h3>
            <div className="muted">Select an instance to apply Max FPS options, Sodium threading, and G1GC tuning.</div>
          </div>
          {instances.length > 0 && (
            <div className="row">
              <select
                className="inp"
                style={{ minWidth: 220 }}
                value={cur?.id ?? ""}
                onChange={(e) => select(e.target.value)}
                aria-label="Target instance for FPS Booster"
              >
                {instances.map((i) => (
                  <option key={i.id} value={i.id}>
                    {i.name} ({i.mcVersion} · {loaderLabel(i)})
                  </option>
                ))}
              </select>
              {cur && (
                <button
                  className="btn"
                  onClick={() => {
                    select(cur.id);
                    openModal("mods");
                  }}
                >
                  <Icon name="puzzle" /> Manage Mods
                </button>
              )}
            </div>
          )}
        </div>

        {!cur ? (
          <div className="empty">
            <div className="muted" style={{ marginBottom: 10 }}>
              No Minecraft instance created yet. Create a Fabric or NeoForge instance to boost FPS.
            </div>
            <button className="btn primary" onClick={() => openModal("new")}>
              <Icon name="plus" /> Create Instance
            </button>
          </div>
        ) : (
          <>
            <div className="card" style={{ marginBottom: 10 }}>
              <div className="row wrap" style={{ justifyContent: "space-between", marginBottom: 6 }}>
                <h3 style={{ margin: 0 }}>
                  <Icon name="sliders" /> Direct RAM Allocation
                </h3>
                <button
                  className="smallbtn"
                  type="button"
                  onClick={() => {
                    void saveSettings({ defaultMinRamMb: cur.minRamMb, defaultMaxRamMb: cur.maxRamMb });
                    toast("Saved current Min/Max RAM as default for new profiles");
                  }}
                >
                  Save as New Profile Default
                </button>
              </div>
              <p className="muted" style={{ marginTop: 0 }}>
                Set any Min/Max RAM directly in GB (supports decimals like 2.1, 2.5, 10, 12, 100 GB) with zero automatic adaptation or capping.
              </p>
              <RamControl
                label="Minimum RAM"
                valueMb={cur.minRamMb}
                onChangeMb={(v) => void saveInstance({ ...cur, minRamMb: v })}
              />
              <RamControl
                label="Maximum RAM"
                valueMb={cur.maxRamMb}
                onChangeMb={(v) => void saveInstance({ ...cur, maxRamMb: v })}
                showPresets
              />
            </div>
            <Booster
              instId={cur.id}
              running={running}
              onDone={() => {
                void useApp.getState().init();
              }}
            />
          </>
        )}
      </div>
    </div>
  );
}
