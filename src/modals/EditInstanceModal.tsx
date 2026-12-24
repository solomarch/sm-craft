import { useEffect, useMemo, useState } from "react";
import { api, errText, Instance, VersionMigrationPlan } from "../lib/api";
import { RamControl } from "../components/RamControl";
import { useApp } from "../store/app";
import { Icon } from "../components/Icon";
import { LoaderPicker } from "../components/LoaderPicker";

function Toggle({ on, onChange }: { on: boolean; onChange: (v: boolean) => void }) {
  return <button className={"toggle" + (on ? " on" : "")} onClick={() => onChange(!on)} aria-pressed={on} />;
}

export function EditInstanceModal() {
  const id = useApp((s) => s.selectedId);
  const original = useApp((s) => s.instances.find((i) => i.id === id));
  const settings = useApp((s) => s.settings);
  const accounts = useApp((s) => s.accounts);
  const java = useApp((s) => s.java);
  const refreshJava = useApp((s) => s.refreshJava);
  const versions = useApp((s) => s.versions);
  const loadVersions = useApp((s) => s.loadVersions);
  const saveInstance = useApp((s) => s.saveInstance);
  const adoptInstance = useApp((s) => s.adoptInstance);
  const closeModal = useApp((s) => s.closeModal);

  const [inst, setInst] = useState<Instance | null>(original ?? null);
  const [supported, setSupported] = useState(true);
  const [busy, setBusy] = useState(false);
  const [convertMode, setConvertMode] = useState<"copy" | "source">("copy");
  const [migrationPlan, setMigrationPlan] = useState<{
    fixed: Instance;
    plan: VersionMigrationPlan;
  } | null>(null);
  const toast = useApp((s) => s.toast);

  useEffect(() => {
    if (java.length === 0) void refreshJava();
    if (versions.length === 0) void loadVersions();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const versionChoices = useMemo(() => {
    const releases = versions.filter((v) => v.kind === "release").map((v) => v.id);
    if (inst?.mcVersion && !releases.includes(inst.mcVersion)) {
      return [inst.mcVersion, ...releases];
    }
    return releases;
  }, [versions, inst?.mcVersion]);

  if (!inst) return null;
  const set = <K extends keyof Instance>(k: K, v: Instance[K]) => setInst({ ...inst, [k]: v });

  const applyAndSave = async (fixed: Instance, plan: VersionMigrationPlan | null, asCopy = false) => {
    setBusy(true);
    try {
      let next = fixed;
      if (
        original &&
        (fixed.mcVersion !== original.mcVersion ||
          fixed.loader !== original.loader ||
          fixed.loaderVersion !== original.loaderVersion)
      ) {
        const changed = await api.applyVersionChange(
          original.id,
          fixed.mcVersion,
          fixed.loader,
          fixed.loaderVersion,
          plan,
          asCopy,
        );
        next = {
          ...fixed,
          id: changed.id,
          name: changed.name,
          mcVersion: changed.mcVersion,
          loader: changed.loader,
          loaderVersion: changed.loaderVersion,
        };
        if (plan && (plan.compatible.length > 0 || plan.incompatible.length > 0)) {
          toast(
            `${asCopy ? `Created "${changed.name}" on` : "Switched to"} ${next.mcVersion} (${next.loader}): ${plan.compatible.length} mod${plan.compatible.length === 1 ? "" : "s"} migrated, ${plan.incompatible.length} incompatible moved to mods-backup.`,
          );
        } else if (asCopy) {
          toast(`Created "${changed.name}" on ${next.mcVersion} (${next.loader}).`);
        }
        if (asCopy) {
          await adoptInstance(changed);
          return;
        }
      }
      if (await saveInstance(next)) closeModal();
    } catch (e) {
      toast(errText(e), "error");
    } finally {
      setBusy(false);
    }
  };

  const save = async () => {
    const fixed = { ...inst, name: inst.name.trim() || inst.mcVersion };
    if (
      original &&
      (fixed.mcVersion !== original.mcVersion || fixed.loader !== original.loader)
    ) {
      setBusy(true);
      try {
        const plan = await api.planVersionChange(original.id, fixed.mcVersion, fixed.loader);
        setConvertMode("copy");
        setMigrationPlan({ fixed, plan });
        setBusy(false);
        return;
      } catch (e) {
        toast(errText(e), "error");
        setBusy(false);
        return;
      }
    }
    await applyAndSave(fixed, null, false);
  };

  return (
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && closeModal()}>
      <div className="modal">
        <div className="mhead">
          Edit {original?.name}
          <button className="btn ghost" onClick={closeModal} aria-label="Close">
            <Icon name="x" />
          </button>
        </div>
        <div className="mbody">
          <div className="section-title">General</div>
          <div className="field">
            <label>Name</label>
            <input type="text" value={inst.name} onChange={(e) => set("name", e.target.value)} />
          </div>
          <div className="field">
            <label>Group</label>
            <select value={inst.group} onChange={(e) => set("group", e.target.value)}>
              <option value="">No group</option>
              {settings.groups.map((g) => (
                <option key={g} value={g}>
                  {g}
                </option>
              ))}
            </select>
          </div>
          <div className="field">
            <label>Account</label>
            <select value={inst.accountId ?? ""} onChange={(e) => set("accountId", e.target.value || null)}>
              <option value="">Use the active account</option>
              {accounts.accounts.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.username}
                </option>
              ))}
            </select>
          </div>
          <div className="field">
            <label>Notes</label>
            <textarea rows={2} value={inst.notes} onChange={(e) => set("notes", e.target.value)} />
          </div>

          <div className="field">
            <label>Minecraft</label>
            <select
              value={inst.mcVersion}
              onChange={(e) => setInst({ ...inst, mcVersion: e.target.value, loaderVersion: "" })}
            >
              {versionChoices.map((v) => (
                <option key={v} value={v}>
                  {v}
                </option>
              ))}
            </select>
          </div>
          <LoaderPicker
            mcVersion={inst.mcVersion}
            loader={inst.loader}
            loaderVersion={inst.loaderVersion}
            onChange={(l, v) => setInst({ ...inst, loader: l, loaderVersion: v })}
            onSupport={setSupported}
          />
          {original && (inst.mcVersion !== original.mcVersion || inst.loader !== original.loader) && (
            <div className="hint" style={{ marginLeft: 128 }}>
              Compatible mods will automatically upgrade or downgrade to {inst.mcVersion} ({inst.loader}). Any
              incompatible mods will be listed for your confirmation before removal.
            </div>
          )}

          <div className="section-title" style={{ marginTop: 14 }}>
            Java
          </div>
          <div className="field">
            <label>Java</label>
            <select value={inst.javaPath ?? ""} onChange={(e) => set("javaPath", e.target.value || null)}>
              <option value="">Auto (recommended)</option>
              {java.map((j) => (
                <option key={j.path} value={j.path}>
                  Java {j.major} · {j.vendor || "unknown"} · {j.version}
                </option>
              ))}
              {inst.javaPath && !java.some((j) => j.path === inst.javaPath) && (
                <option value={inst.javaPath}>{inst.javaPath}</option>
              )}
            </select>
          </div>
          <div className="field">
            <label>Custom path</label>
            <input
              type="text"
              placeholder="Leave empty for Auto"
              value={inst.javaPath ?? ""}
              onChange={(e) => set("javaPath", e.target.value.trim() === "" ? null : e.target.value)}
            />
          </div>
          <RamControl label="Minimum RAM" valueMb={inst.minRamMb} onChangeMb={(v) => set("minRamMb", v)} />
          <RamControl label="Maximum RAM" valueMb={inst.maxRamMb} onChangeMb={(v) => set("maxRamMb", v)} showPresets />
          <div className="field">
            <label>JVM arguments</label>
            <input
              type="text"
              placeholder="-XX:+UseG1GC"
              value={inst.jvmArgs}
              onChange={(e) => set("jvmArgs", e.target.value)}
            />
          </div>

          <div className="section-title" style={{ marginTop: 14 }}>
            Window and graphics
          </div>
          <div className="field">
            <label>Window size</label>
            <div className="row">
              <input
                type="number"
                min={0}
                value={inst.windowWidth || ""}
                placeholder="Width"
                onChange={(e) => set("windowWidth", Number(e.target.value) || 0)}
                style={{ width: 80 }}
              />
              ×
              <input
                type="number"
                min={0}
                value={inst.windowHeight || ""}
                placeholder="Height"
                onChange={(e) => set("windowHeight", Number(e.target.value) || 0)}
                style={{ width: 80 }}
              />
              <span style={{ color: "var(--muted)" }}>Empty uses the game default</span>
            </div>
          </div>
          <div className="field">
            <label>NVIDIA GPU</label>
            <div className="row">
              <Toggle on={inst.useNvidiaGpu} onChange={(v) => set("useNvidiaGpu", v)} />
              <span style={{ color: "var(--muted)" }}>
                Run on the dedicated GPU (Windows high-performance preference, Linux PRIME offload)
              </span>
            </div>
          </div>
        </div>
        <div className="mfoot">
          <button className="btn" onClick={closeModal} disabled={busy}>
            Cancel
          </button>
          <button className="btn primary" onClick={save} disabled={!supported || busy}>
            {busy ? "Checking mods…" : "Save"}
          </button>
        </div>
        {migrationPlan && (
          <div className="confirm">
            <div className="confirmbox" style={{ maxWidth: 560 }}>
              <strong>
                Convert to Minecraft {migrationPlan.plan.targetMcVersion} ({migrationPlan.plan.targetLoader})
              </strong>
              <div className="convert-choices">
                <button
                  type="button"
                  className={"convert-choice" + (convertMode === "copy" ? " on" : "")}
                  onClick={() => setConvertMode("copy")}
                >
                  <div className="convert-choice-head">
                    <strong>Convert a copy</strong>
                    <span className="tag dep">Recommended</span>
                  </div>
                  <div className="convert-choice-pros">
                    Pros: Keeps your original instance untouched as a safe backup and creates "{migrationPlan.fixed.name} ({migrationPlan.plan.targetMcVersion})".
                  </div>
                </button>
                <button
                  type="button"
                  className={"convert-choice" + (convertMode === "source" ? " on" : "")}
                  onClick={() => setConvertMode("source")}
                >
                  <div className="convert-choice-head">
                    <strong>Convert original</strong>
                  </div>
                  <div className="convert-choice-pros">
                    Pros: Saves disk space and updates this instance directly in place without creating a second copy.
                  </div>
                </button>
              </div>
              {migrationPlan.plan.compatible.length > 0 && (
                <>
                  <div className="muted" style={{ margin: "8px 0 4px" }}>
                    Will automatically upgrade / downgrade ({migrationPlan.plan.compatible.length}):
                  </div>
                  <ul>
                    {migrationPlan.plan.compatible.map((m) => (
                      <li key={m.filename}>
                        {m.title}{" "}
                        <span className="muted">
                          {m.fromVersion} → {m.toVersionNumber}
                        </span>
                      </li>
                    ))}
                  </ul>
                </>
              )}
              {migrationPlan.plan.incompatible.length > 0 && (
                <>
                  <div style={{ margin: "8px 0 4px", color: "var(--danger)", fontWeight: 600 }}>
                    Incompatible — will be removed to mods-backup ({migrationPlan.plan.incompatible.length}):
                  </div>
                  <ul>
                    {migrationPlan.plan.incompatible.map((m) => (
                      <li key={m.filename}>
                        {m.title} <span className="muted">— {m.reason}</span>
                      </li>
                    ))}
                  </ul>
                </>
              )}
              {migrationPlan.plan.compatible.length === 0 && migrationPlan.plan.incompatible.length === 0 && (
                <div className="muted" style={{ margin: "8px 0 4px" }}>
                  No mods need changes for this version.
                </div>
              )}
              <div className="row" style={{ justifyContent: "flex-end", marginTop: 10 }}>
                <button className="btn" onClick={() => setMigrationPlan(null)} disabled={busy}>
                  Cancel
                </button>
                <button
                  className={"btn " + (migrationPlan.plan.incompatible.length > 0 ? "danger" : "primary")}
                  disabled={busy}
                  onClick={() => {
                    const mp = migrationPlan;
                    const asCopy = convertMode === "copy";
                    setMigrationPlan(null);
                    void applyAndSave(mp.fixed, mp.plan, asCopy);
                  }}
                >
                  {convertMode === "copy"
                    ? migrationPlan.plan.incompatible.length > 0
                      ? "Create Copy & Remove Incompatible"
                      : "Create Converted Copy"
                    : migrationPlan.plan.incompatible.length > 0
                      ? "Convert Original & Remove Incompatible"
                      : "Convert Original"}
                </button>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
