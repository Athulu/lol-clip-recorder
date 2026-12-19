import { type ReactNode, useCallback, useEffect, useId, useState } from "react";
import { getConfig, listAudioDevices, saveConfig } from "../backend";
import { errorText } from "../format";
import { locale, t } from "../i18n";
import {
  DEFAULT_CONFIG,
  HOTKEYS,
  KEEP_GROUPS,
  type KeepGroup,
  MAX_REPLAY_SECONDS,
  MAX_SECONDS,
  MIN_REPLAY_SECONDS,
  QUALITIES,
  type SecondsField,
  hourSize,
  isValidConfig,
  isValidReplaySeconds,
  isValidSeconds,
  keepsGroup,
  toggleGroup,
  withCurrent,
} from "../settings";
import type { AppConfig, Language, Quality, RecordingMode } from "../types";

const RESOLUTIONS = ["1280x720", "1920x1080", "2560x1440", "3840x2160"];
const FRAME_RATES = [30, 60, 120];
const ENCODERS: Record<string, string> = {
  h264_nvenc: "NVIDIA (NVENC)",
  h264_amf: "AMD (AMF)",
  h264_qsv: "Intel (Quick Sync)",
  hevc_nvenc: "NVIDIA (NVENC), HEVC",
  hevc_amf: "AMD (AMF), HEVC",
  hevc_qsv: "Intel (Quick Sync), HEVC",
};
const DEFAULT_MIC = "default";

type Status = { kind: "ok" | "error"; text: string };

const LANGUAGES: Record<Language, string> = { pl: "Polski", en: "English" };

interface SettingsViewProps {
  onLanguage: (language: Language) => void;
}

export default function SettingsView({ onLanguage }: SettingsViewProps) {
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
        <h2 className="mb-4 text-xl font-semibold">{t("settings.title")}</h2>
        {loadError ? (
          <div role="alert" className="rounded-lg border border-death/50 bg-panel p-4 text-sm">
            <p className="break-words">{loadError}</p>
            <p className="mt-2 text-slate-400">
              {t("settings.loadFailedHint")}
            </p>
            <div className="mt-4 flex gap-2">
              <button type="button" className="button" onClick={() => void load()}>
                {t("retry")}
              </button>
              <button type="button" className="button" onClick={() => setConfig(DEFAULT_CONFIG)}>
                {t("settings.useDefaults")}
              </button>
            </div>
          </div>
        ) : (
          <p className="text-slate-400">{t("loading")}</p>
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
      onLanguage(config.language);
      // Backend uzupełnia pusty folder, więc formularz pokazuje to, co trafiło do pliku.
      await load();
      setStatus({ kind: "ok", text: t("settings.saved") });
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
      min={0}
      max={MAX_SECONDS}
      valid={isValidSeconds(config[field])}
      value={config[field]}
      onChange={(value) => update({ [field]: value })}
    />
  );

  const microphones = withCurrent(
    [...new Set([DEFAULT_MIC, ...(devices ?? [])])],
    config.mic_device,
  );
  const microphoneLabel = (device: string) => {
    if (device === DEFAULT_MIC) return t("settings.micDefault");
    return devices && !devices.includes(device) ? t("settings.micUnavailable", { name: device }) : device;
  };

  return (
    <section className="mx-auto max-w-3xl">
      <h2 className="mb-4 text-xl font-semibold">{t("settings.title")}</h2>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          void save();
        }}
      >
        <fieldset disabled={saving} className="space-y-4">
          <Panel title={t("settings.app")}>
            <Select
              label="Język / Language"
              value={config.language}
              options={Object.keys(LANGUAGES)}
              optionLabel={(value) => LANGUAGES[value as Language]}
              onChange={(language) => update({ language: language as Language })}
            />
          </Panel>

          <Panel title={t("settings.video")}>
            <Select
              label={t("settings.resolution")}
              value={config.resolution}
              options={withCurrent(RESOLUTIONS, config.resolution)}
              optionLabel={(value) => value.replace("x", " × ")}
              onChange={(resolution) => update({ resolution })}
            />
            <Select
              label={t("settings.fps")}
              value={String(config.fps)}
              options={withCurrent(FRAME_RATES, config.fps).map(String)}
              optionLabel={(value) => `${value} FPS`}
              onChange={(fps) => update({ fps: Number(fps) })}
            />
            <Select
              label={t("settings.quality")}
              hint={t("settings.qualityHint")}
              value={config.quality}
              options={QUALITIES}
              optionLabel={(value) =>
                t(`settings.quality.${value as Quality}`, {
                  size: hourSize(config, value as Quality).toLocaleString(locale(), {
                    maximumFractionDigits: 1,
                  }),
                })
              }
              onChange={(quality) => update({ quality: quality as Quality })}
            />
            <Select
              label={t("settings.encoder")}
              hint={t("settings.encoderHint")}
              value={config.encoder}
              options={withCurrent(Object.keys(ENCODERS), config.encoder)}
              optionLabel={(value) => ENCODERS[value] ?? value}
              onChange={(encoder) => update({ encoder })}
            />
          </Panel>

          <Panel title={t("settings.audio")}>
            <Toggle
              label={t("settings.audioSystem")}
              checked={config.audio_system}
              onChange={(audio_system) => update({ audio_system })}
            />
            <Toggle
              label={t("settings.audioMic")}
              hint={t("settings.audioMicHint")}
              checked={config.audio_mic}
              onChange={(audio_mic) => update({ audio_mic })}
            />
            <Select
              label={t("settings.mic")}
              hint={devicesError ? t("settings.micListFailed", { error: devicesError }) : undefined}
              disabled={!config.audio_mic}
              value={config.mic_device}
              options={microphones}
              optionLabel={microphoneLabel}
              onChange={(mic_device) => update({ mic_device })}
            />
          </Panel>

          <Panel title={t("settings.detection")}>
            {secondsField(
              "seconds_before",
              t("settings.before"),
              t("settings.beforeHint"),
            )}
            {secondsField(
              "seconds_after",
              t("settings.after"),
              t("settings.afterHint"),
            )}
            {secondsField(
              "merge_window",
              t("settings.merge"),
              t("settings.mergeHint"),
            )}
            <Toggle
              label={t("settings.ultimates")}
              hint={t("settings.ultimatesHint")}
              checked={config.track_ultimates}
              onChange={(track_ultimates) => update({ track_ultimates })}
            />
          </Panel>

          <Panel title={t("settings.replay")}>
            <Select
              label={t("settings.hotkey")}
              hint={t("settings.hotkeyHint")}
              value={config.replay_hotkey}
              options={withCurrent(HOTKEYS, config.replay_hotkey)}
              optionLabel={(value) => value}
              onChange={(replay_hotkey) => update({ replay_hotkey })}
            />
            <SecondsInput
              label={t("settings.replaySeconds")}
              hint={t("settings.replaySecondsHint")}
              min={MIN_REPLAY_SECONDS}
              max={MAX_REPLAY_SECONDS}
              valid={isValidReplaySeconds(config.replay_seconds)}
              value={config.replay_seconds}
              onChange={(replay_seconds) => update({ replay_seconds })}
            />
          </Panel>

          <Panel title={t("settings.storage")}>
            <Select
              label={t("settings.mode")}
              hint={t("settings.modeHint")}
              value={config.recording_mode}
              options={["full", "actions"]}
              optionLabel={(value) => t(`settings.mode.${value as RecordingMode}`)}
              onChange={(mode) => update({ recording_mode: mode as RecordingMode })}
            />
            <fieldset
              disabled={config.recording_mode !== "actions"}
              className="grid grid-cols-[14rem_1fr] gap-x-4 disabled:opacity-50"
            >
              <legend className="contents">
                <span className="text-sm">{t("settings.keep")}</span>
              </legend>
              <div>
                <div className="grid grid-cols-3 gap-2">
                  {(Object.keys(KEEP_GROUPS) as KeepGroup[]).map((group) => (
                    <Toggle
                      key={group}
                      label={t(`settings.keep.${group}`)}
                      checked={keepsGroup(config.keep_events, group)}
                      onChange={(checked) =>
                        update({ keep_events: toggleGroup(config.keep_events, group, checked) })
                      }
                    />
                  ))}
                </div>
                <p className="mt-2 text-xs text-slate-400">{t("settings.keepHint")}</p>
              </div>
            </fieldset>
            <Field
              label={t("settings.folder")}
              hint={t("settings.folderHint")}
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
              {saving ? t("settings.saving") : t("settings.save")}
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
  min: number;
  max: number;
  valid: boolean;
  value: number;
  onChange: (value: number) => void;
}

function SecondsInput({ label, hint, min, max, valid, value, onChange }: SecondsInputProps) {
  return (
    <Field label={label} hint={valid ? hint : t("settings.range", { min, max })}>
      {(id) => (
        <input
          id={id}
          type="number"
          min={min}
          max={max}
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
