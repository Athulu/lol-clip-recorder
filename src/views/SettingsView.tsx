import { type ReactNode, useCallback, useEffect, useId, useState } from "react";
import { getConfig, listAudioDevices, saveConfig } from "../backend";
import { errorText } from "../format";
import {
  DEFAULT_CONFIG,
  MAX_SECONDS,
  type SecondsField,
  isValidConfig,
  isValidSeconds,
  withCurrent,
} from "../settings";
import type { AppConfig } from "../types";

const RESOLUTIONS = ["1280x720", "1920x1080", "2560x1440", "3840x2160"];
const FRAME_RATES = [30, 60, 120];
const ENCODERS: Record<string, string> = {
  h264_nvenc: "NVIDIA (NVENC)",
  h264_amf: "AMD (AMF)",
  h264_qsv: "Intel (Quick Sync)",
};
const DEFAULT_MIC = "default";

type Status = { kind: "ok" | "error"; text: string };

export default function SettingsView() {
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [devices, setDevices] = useState<string[] | null>(null);
  const [devicesError, setDevicesError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [status, setStatus] = useState<Status | null>(null);

  const load = useCallback(async () => {
    try {
      setConfig(await getConfig());
      setLoadError(null);
    } catch (err) {
      setLoadError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void load();
    listAudioDevices().then(setDevices, (err) => setDevicesError(errorText(err)));
  }, [load]);

  if (!config) {
    return (
      <section className="mx-auto max-w-3xl">
        <h2 className="mb-4 text-xl font-semibold">Ustawienia</h2>
        {loadError ? (
          <div role="alert" className="rounded-lg border border-death/50 bg-panel p-4 text-sm">
            <p className="break-words">{loadError}</p>
            <p className="mt-2 text-slate-400">
              Możesz zacząć od ustawień domyślnych. Plik zostanie zastąpiony dopiero po zapisaniu.
            </p>
            <div className="mt-4 flex gap-2">
              <button type="button" className="button" onClick={() => void load()}>
                Spróbuj ponownie
              </button>
              <button type="button" className="button" onClick={() => setConfig(DEFAULT_CONFIG)}>
                Użyj domyślnych
              </button>
            </div>
          </div>
        ) : (
          <p className="text-slate-400">Wczytywanie…</p>
        )}
      </section>
    );
  }

  const update = (change: Partial<AppConfig>) => {
    setConfig({ ...config, ...change });
    setStatus(null);
  };

  const save = async () => {
    setSaving(true);
    setStatus(null);
    try {
      await saveConfig(config);
      // Backend uzupełnia pusty folder, więc formularz pokazuje to, co trafiło do pliku.
      await load();
      setStatus({ kind: "ok", text: "Zapisano. Zmiany zadziałają od następnego meczu." });
    } catch (err) {
      setStatus({ kind: "error", text: errorText(err) });
    } finally {
      setSaving(false);
    }
  };

  const secondsField = (field: SecondsField, label: string, hint: string) => (
    <SecondsInput
      label={label}
      hint={hint}
      value={config[field]}
      onChange={(value) => update({ [field]: value })}
    />
  );

  const microphones = withCurrent(
    [...new Set([DEFAULT_MIC, ...(devices ?? [])])],
    config.mic_device,
  );
  const microphoneLabel = (device: string) => {
    if (device === DEFAULT_MIC) return "Domyślny mikrofon Windows";
    return devices && !devices.includes(device) ? `${device} (niedostępny)` : device;
  };

  return (
    <section className="mx-auto max-w-3xl">
      <h2 className="mb-4 text-xl font-semibold">Ustawienia</h2>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          void save();
        }}
      >
        <fieldset disabled={saving} className="space-y-4">
          <Panel title="Obraz">
            <Select
              label="Rozdzielczość"
              value={config.resolution}
              options={withCurrent(RESOLUTIONS, config.resolution)}
              optionLabel={(value) => value.replace("x", " × ")}
              onChange={(resolution) => update({ resolution })}
            />
            <Select
              label="Klatki na sekundę"
              value={String(config.fps)}
              options={withCurrent(FRAME_RATES, config.fps).map(String)}
              optionLabel={(value) => `${value} FPS`}
              onChange={(fps) => update({ fps: Number(fps) })}
            />
            <Select
              label="Enkoder"
              hint="Wybierz producenta karty graficznej, która ma kodować obraz."
              value={config.encoder}
              options={withCurrent(Object.keys(ENCODERS), config.encoder)}
              optionLabel={(value) => ENCODERS[value] ?? value}
              onChange={(encoder) => update({ encoder })}
            />
          </Panel>

          <Panel title="Dźwięk">
            <Toggle
              label="Nagrywaj dźwięk systemowy"
              checked={config.audio_system}
              onChange={(audio_system) => update({ audio_system })}
            />
            <Toggle
              label="Nagrywaj mikrofon"
              hint="Trafia na osobną ścieżkę dźwiękową."
              checked={config.audio_mic}
              onChange={(audio_mic) => update({ audio_mic })}
            />
            <Select
              label="Mikrofon"
              hint={devicesError ? `Nie udało się pobrać listy: ${devicesError}` : undefined}
              disabled={!config.audio_mic}
              value={config.mic_device}
              options={microphones}
              optionLabel={microphoneLabel}
              onChange={(mic_device) => update({ mic_device })}
            />
          </Panel>

          <Panel title="Wykrywanie akcji">
            {secondsField(
              "seconds_before",
              "Sekundy przed akcją",
              "Tyle przed pierwszą akcją zaczyna się okno.",
            )}
            {secondsField(
              "seconds_after",
              "Sekundy po akcji",
              "Tyle po ostatniej akcji kończy się okno.",
            )}
            {secondsField(
              "merge_window",
              "Łączenie akcji (sekundy)",
              "Akcja w tym czasie po końcu okna wydłuża je, zamiast tworzyć nowe.",
            )}
            <Toggle
              label="Śledź użycie ulta"
              hint="Działa tylko wtedy, gdy gra udostępnia czas odnowienia ulta."
              checked={config.track_ultimates}
              onChange={(track_ultimates) => update({ track_ultimates })}
            />
          </Panel>

          <Panel title="Zapis">
            <Field
              label="Folder nagrań"
              hint="Pełna ścieżka. Puste pole oznacza folder domyślny. Po zmianie historia pokazuje mecze z nowego folderu, a stare nagrania zostają na miejscu."
            >
              {(id) => (
                <input
                  id={id}
                  type="text"
                  spellCheck={false}
                  className="input"
                  value={config.output_dir}
                  onChange={(event) => update({ output_dir: event.target.value })}
                />
              )}
            </Field>
          </Panel>

          <div className="flex items-center gap-4">
            <button
              type="submit"
              disabled={!isValidConfig(config)}
              className="button shrink-0 border-blue-600 bg-blue-600 text-white hover:bg-blue-700"
            >
              {saving ? "Zapisywanie…" : "Zapisz ustawienia"}
            </button>
            <p
              role="status"
              className={`min-w-0 text-sm break-words ${status?.kind === "error" ? "text-red-300" : "text-slate-300"}`}
            >
              {status?.text}
            </p>
          </div>
        </fieldset>
      </form>
    </section>
  );
}

function Panel({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="rounded-lg border border-edge bg-panel p-4">
      <h3 className="mb-3 font-medium">{title}</h3>
      <div className="space-y-4">{children}</div>
    </div>
  );
}

interface FieldProps {
  label: string;
  hint?: string;
  children: (id: string) => ReactNode;
}

function Field({ label, hint, children }: FieldProps) {
  const id = useId();
  return (
    <div className="grid grid-cols-[14rem_1fr] gap-x-4">
      <label htmlFor={id} className="py-2 text-sm">
        {label}
      </label>
      <div className="min-w-0">
        {children(id)}
        {hint && <p className="mt-1 text-xs text-slate-400">{hint}</p>}
      </div>
    </div>
  );
}

interface SelectProps {
  label: string;
  hint?: string;
  disabled?: boolean;
  value: string;
  options: string[];
  optionLabel: (value: string) => string;
  onChange: (value: string) => void;
}

function Select({ label, hint, disabled, value, options, optionLabel, onChange }: SelectProps) {
  return (
    <Field label={label} hint={hint}>
      {(id) => (
        <select
          id={id}
          className="input"
          disabled={disabled}
          value={value}
          onChange={(event) => onChange(event.target.value)}
        >
          {options.map((option) => (
            <option key={option} value={option}>
              {optionLabel(option)}
            </option>
          ))}
        </select>
      )}
    </Field>
  );
}

interface SecondsInputProps {
  label: string;
  hint: string;
  value: number;
  onChange: (value: number) => void;
}

function SecondsInput({ label, hint, value, onChange }: SecondsInputProps) {
  const valid = isValidSeconds(value);
  return (
    <Field label={label} hint={valid ? hint : `Podaj liczbę całkowitą od 0 do ${MAX_SECONDS}.`}>
      {(id) => (
        <input
          id={id}
          type="number"
          min={0}
          max={MAX_SECONDS}
          step={1}
          aria-invalid={!valid}
          className="input aria-invalid:border-death"
          value={Number.isNaN(value) ? "" : value}
          onChange={(event) => onChange(event.target.valueAsNumber)}
        />
      )}
    </Field>
  );
}

interface ToggleProps {
  label: string;
  hint?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}

function Toggle({ label, hint, checked, onChange }: ToggleProps) {
  return (
    <label className="flex cursor-pointer items-start gap-3 text-sm">
      <input
        type="checkbox"
        role="switch"
        className="mt-0.5 size-4 accent-accent"
        checked={checked}
        onChange={(event) => onChange(event.target.checked)}
      />
      <span>
        {label}
        {hint && <span className="mt-1 block text-xs text-slate-400">{hint}</span>}
      </span>
    </label>
  );
}
