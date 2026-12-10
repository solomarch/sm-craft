import { useEffect, useState } from "react";

const PRESETS_GB = [2, 2.5, 4, 6, 8, 10, 12, 16];

export function RamControl({
  label,
  valueMb,
  onChangeMb,
  showPresets = false,
  sliderMaxMb = 32768,
}: {
  label: string;
  valueMb: number;
  onChangeMb: (mb: number) => void;
  showPresets?: boolean;
  sliderMaxMb?: number;
}) {
  const [gbDraft, setGbDraft] = useState(() => String(Math.round((valueMb / 1024) * 100) / 100));

  useEffect(() => {
    const parsed = parseFloat(gbDraft);
    const currentMb = Number.isFinite(parsed) ? Math.round(parsed * 1024) : -1;
    if (Math.abs(currentMb - valueMb) > 2) {
      setGbDraft(String(Math.round((valueMb / 1024) * 100) / 100));
    }
  }, [valueMb]); // eslint-disable-line react-hooks/exhaustive-deps

  const commitGb = (raw: string) => {
    setGbDraft(raw);
    const n = parseFloat(raw);
    if (Number.isFinite(n) && n > 0) {
      onChangeMb(Math.max(128, Math.round(n * 1024)));
    }
  };

  const dynMax = Math.max(sliderMaxMb, valueMb);

  return (
    <div className="ram-ctl">
      <div className="ram-row">
        <label className="ram-lbl">{label}</label>
        <input
          type="range"
          min={256}
          max={dynMax}
          step={128}
          value={Math.min(dynMax, Math.max(256, valueMb))}
          onChange={(e) => onChangeMb(Number(e.target.value))}
          className="ram-slider"
        />
        <div className="ram-gb-box">
          <input
            type="number"
            step="any"
            min="0.25"
            value={gbDraft}
            onChange={(e) => commitGb(e.target.value)}
            aria-label={`${label} in GB`}
          />
          <span>GB</span>
        </div>
        <span className="ram-mb">{valueMb} MB</span>
      </div>
      {showPresets && (
        <div className="ram-presets">
          {PRESETS_GB.map((g) => {
            const mb = Math.round(g * 1024);
            return (
              <button
                key={g}
                type="button"
                className={"pill" + (Math.abs(valueMb - mb) <= 8 ? " on" : "")}
                onClick={() => onChangeMb(mb)}
              >
                {g} GB
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
