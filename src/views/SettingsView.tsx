import { type ReactNode, useCallback, useEffect, useId, useRef, useState } from "react";
import { getConfig, listAudioDevices, saveConfig } from "../backend";
import { errorText } from "../format";
import { locale, t } from "../i18n";
import {
  DEFAULT_CONFIG,
  KEEP_GROUPS,
  type KeepGroup,
  MAX_REPLAY_SECONDS,
  MAX_SECONDS,
  MIN_REPLAY_SECONDS,
  QUALITIES,
  type SecondsField,
  hourSize,
  isValidReplaySeconds,
  isValidSeconds,
  keepsGroup,
  toggleGroup,
  validChange,
  withCurrent,
} from "../settings";
import type { AppConfig, Language, Quality, RecordingMode } from "../types";
import HotkeyInput from "./HotkeyInput";
import Icon from "./Icon";
import type { ToastMessage } from "./Toast";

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

const LANGUAGES: Record<Language, string> = { pl: "Polski", en: "English" };

interface SettingsViewProps {
  onLanguage: (language: Language) => void;
  onToast: (toast: ToastMessage | null) => void;
}

/** Każda zmiana jest zapisywana od razu. */
export default function SettingsView({ onLanguage, onToast }: SettingsViewProps) {
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [devices, setDevices] = useState<string[] | null>(null);
  const [devicesError, setDevicesError] = useState<string | null>(null);
  const saved = useRef<AppConfig>(DEFAULT_CONFIG);
  const queue = useRef<Promise<unknown>>(Promise.resolve());

  const load = useCallback(async () => {
    try {
      const loaded = await getConfig();
      saved.current = loaded;
      setConfig(loaded);
      setLoadError(null);
    } catch (err) {
      setLoadError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void load();
    listAudioDevices().then(setDevices, (err) => setDevicesError(errorText(err)));
  }, [load]);

  // Cofnięcie po wyjściu z tego widoku nie odświeżyłoby formularza.
  useEffect(() => () => onToast(null), [onToast]);

  /** Zapisy idą po kolei i zmieniają tylko swoje pola, więc szybkie zmiany się nie nadpisują. */
  const save = (change: Partial<AppConfig>): Promise<boolean> => {
    const run = async () => {
      const next = { ...saved.current, ...change };
      try {
        await saveConfig(next);
        saved.current = next;
        return true;
      } catch (err) {
        onToast({ kind: "error", text: errorText(err) });
        return false;
      }
    };
    const result = queue.current.then(run);
    queue.current = result;
    return result;
  };

  const startWithDefaults = async () => {
    if (!(await save(DEFAULT_CONFIG))) return;
    onLanguage(DEFAULT_CONFIG.language);
    await load();
  };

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
                <Icon name="refresh" />
                {t("retry")}
              </button>
              <button
                type="button"
                className="button"
                onClick={() => void startWithDefaults()}
              >
                <Icon name="undo" />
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
    setConfig((current) => current && { ...current, ...change });
    if (change.language) onLanguage(change.language);
    const valid = validChange(change);
    if (Object.keys(valid).length > 0) void save(valid);
  };

  /** Folder zostaje, bo jego zmiana schowałaby dotychczasową historię. */
  const restoreDefaults = () => {
    const previous = saved.current;
    update({ ...DEFAULT_CONFIG, output_dir: previous.output_dir });
    onToast({
      kind: "ok",
      text: t("settings.restored"),
      action: {
        label: t("undo"),
        icon: "undo",
        run: () => {
          update(previous);
          onToast(null);
        },
      },
    });
  };

  /** Puste pole backend zamienia na folder domyślny, dlatego ścieżka jest czytana z powrotem. */
  const saveFolder = async (folder: string) => {
    if (!(await save({ output_dir: folder }))) return;
    const { output_dir } = await getConfig();
    saved.current = { ...saved.current, output_dir };
    setConfig((current) => current && { ...current, output_dir });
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
      <div className="mb-4 flex items-center justify-between gap-4">
        <div>
          <h2 className="text-xl font-semibold">{t("settings.title")}</h2>
          <p className="mt-1 text-sm text-slate-400">{t("settings.autosave")}</p>
        </div>
        <button type="button" className="button shrink-0" onClick={restoreDefaults}>
          <Icon name="undo" />
          {t("settings.restore")}
        </button>
      </div>
      <div className="space-y-4">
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
            <Field label={t("settings.hotkey")} hint={t("settings.hotkeyHint")}>
              {(id) => (
                <HotkeyInput
                  id={id}
                  value={config.replay_hotkey}
                  onChange={(replay_hotkey) => update({ replay_hotkey })}
                />
              )}
            </Field>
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
                <FolderInput
                  key={config.output_dir}
                  id={id}
                  value={config.output_dir}
                  onSave={(folder) => void saveFolder(folder)}
                />
              )}
            </Field>
          </Panel>

      </div>
    </section>
  );
}

interface FolderInputProps {
  id: string;
  value: string;
  onSave: (folder: string) => void;
}

/** Zapisuje po wyjściu z pola lub klawiszu Enter, aby nie tworzyć folderów z każdej litery. */
function FolderInput({ id, value, onSave }: FolderInputProps) {
  const [draft, setDraft] = useState(value);
  return (
    <input
      id={id}
      type="text"
      spellCheck={false}
      className="input"
      value={draft}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={() => {
        if (draft !== value) onSave(draft);
      }}
      onKeyDown={(event) => {
        if (event.key === "Enter") event.currentTarget.blur();
      }}
    />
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
