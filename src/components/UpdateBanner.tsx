import { useEffect, useState } from "react";
import { api, errText, UpdateInfo } from "../lib/api";
import { useApp } from "../store/app";
import { Icon } from "./Icon";

const DISMISS_KEY = "solocraft.update.dismissed";

/** Checks GitHub for a newer launcher now and every 6 hours; shows a slim banner when one exists. */
export function useUpdate() {
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  const [checking, setChecking] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const check = async () => {
    setChecking(true);
    setError(null);
    try {
      setInfo(await api.checkUpdate());
    } catch (e) {
      setError(typeof e === "string" ? e : "Could not reach GitHub");
    } finally {
      setChecking(false);
    }
  };

  useEffect(() => {
    void check();
    const t = setInterval(check, 6 * 60 * 60 * 1000);
    return () => clearInterval(t);
  }, []);

  return { info, checking, error, check };
}

export function UpdateBanner({ info }: { info: UpdateInfo | null }) {
  const toast = useApp((s) => s.toast);
  const [hidden, setHidden] = useState<string | null>(null);
  const [updating, setUpdating] = useState(false);
  useEffect(() => {
    try {
      setHidden(localStorage.getItem(DISMISS_KEY));
    } catch {
      /* ignore */
    }
  }, []);
  if (!info || !info.available || hidden === info.latest) return null;
  const dismiss = () => {
    setHidden(info.latest);
    try {
      localStorage.setItem(DISMISS_KEY, info.latest);
    } catch {
      /* ignore */
    }
  };
  const installNow = async () => {
    setUpdating(true);
    try {
      const res = await api.applyUpdate();
      toast(res.message);
      if (res.fallbackUrl) {
        await api.openUpdatePage(res.fallbackUrl);
      }
    } catch (e) {
      toast(errText(e), "error");
      await api.openUpdatePage(info.downloadUrl).catch(() => undefined);
    } finally {
      setUpdating(false);
    }
  };
  return (
    <div className="updatebar">
      <Icon name="download" />
      <span>
        <strong>SM Craft {info.latest}</strong> is available (you have {info.current}).
      </span>
      <span className="grow" />
      <button className="btn primary" disabled={updating} onClick={installNow}>
        {updating ? "Updating…" : "Update now"}
      </button>
      <button className="btn" onClick={() => api.openUpdatePage(info.pageUrl).catch(() => undefined)}>
        What's new
      </button>
      <button className="btn ghost" aria-label="Dismiss" onClick={dismiss}>
        <Icon name="x" />
      </button>
    </div>
  );
}
