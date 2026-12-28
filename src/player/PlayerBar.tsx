import { useEffect, useState } from "react";
import type { AudioDevicesView } from "../ipc/bindings/AudioDevicesView";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { OutputRole } from "../ipc/bindings/OutputRole";
import type { PlaybackView } from "../ipc/bindings/PlaybackView";
import type { PreviewView } from "../ipc/bindings/PreviewView";
import type { PlayPos } from "../ipc/bindings/PlayPos";
import { EqButton } from "../equalizer/EqButton";
import { formatDuration } from "../shared/duration";
import { describeItem, itemAt, titleForPath } from "./nowPlaying";
import { usePlayerStore } from "./playerStore";
import { WaveformCanvas, type Fade } from "./WaveformCanvas";
import { useWaveform, useWaveformsStore } from "./waveformStore";
import { listening } from "../shared/listening";
import "./player.css";

/**
 * The bar at the bottom of the window: one row per output, laid out alike so
 * they line up. Main (the speakers): play/pause, fade cortina, what's
 * playing and what's next, volume, device; under them, the playing track's
 * waveform (stopped, the one Play starts with), which seeks. Preview
 * (headphones): the same, with stop instead of fade; it folds to a strip,
 * opening again when a preview starts.
 *
 * `view` names what's playing; `startAt` is where Play starts when nothing is
 * playing. They come from the milonga editor, so the player doesn't depend on it.
 */
export function PlayerBar({ view, startAt }: { view: MilongaView | null; startAt: PlayPos }) {
  const playback = usePlayerStore((s) => s.playback);
  const preview = usePlayerStore((s) => s.preview);
  const devices = usePlayerStore((s) => s.devices);
  const warningClosed = usePlayerStore((s) => s.sharedWarningClosed);
  const error = usePlayerStore((s) => s.error);

  // Playback state comes from Rust: fetch it, then follow its events.
  useEffect(() => {
    return listening(usePlayerStore.getState().start());
  }, []);
  useEffect(() => useWaveformsStore.getState().follow(), []);

  return (
    <section className="player-bar" aria-label="Player">
      <MainRow playback={playback} view={view} devices={devices} startAt={startAt} />
      <PreviewRow preview={preview} view={view} devices={devices} />
      {/* Seen even with the preview folded (the owner's, 2026-12-27). */}
      {devices?.shared && !warningClosed && (
        <p className="device-warning" role="status">
          <span>
            ⚠️ Main and Preview both play on {devices.shared}: the dancers will hear your previews.
          </span>
          <button
            type="button"
            className="device-warning-close"
            aria-label="Close the warning"
            title="Close (it comes back if you choose a shared device, or preview on it while the music plays)"
            onClick={() => usePlayerStore.getState().closeSharedWarning()}
          >
            ×
          </button>
        </p>
      )}
      {error && (
        <p className="player-error" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}

function MainRow({
  playback,
  view,
  devices,
  startAt,
}: {
  playback: PlaybackView | null;
  view: MilongaView | null;
  devices: AudioDevicesView | null;
  startAt: PlayPos;
}) {
  const { playPause, transport, seek } = usePlayerStore.getState();
  const state = playback?.state ?? "stopped";
  const current = playback?.current ?? null;
  const next = playback?.next ?? null;
  const hasTracks = view?.tandas.some((t) => t.tracks.length > 0) ?? false;
  // Rust says what it is now (dragged into a slot, a track is a cortina).
  const cortinaPlaying = state === "playing" && current?.cortina === true;
  const fadeSeconds = (playback?.fadeMs ?? 0) / 1000;
  // Stopped: the track Play starts with, its waveform shown.
  const first = state === "stopped" ? itemAt(view, startAt) : null;

  let nowPlaying;
  if (current) {
    const { title, detail, place } = describeItem(view, current);
    nowPlaying = (
      <>
        <span className="now-title">{title}</span>
        {detail && <span className="now-detail"> — {detail}</span>}
        <span className="now-place"> · {place}</span>
      </>
    );
  } else if (state !== "stopped") {
    nowPlaying = <span className="now-place">Silence before the next track…</span>;
  } else if (first) {
    const { title, detail, place } = describeItem(view, first);
    nowPlaying = (
      <>
        <span className="now-place">Stopped · Play starts with </span>
        <span className="now-title">{title}</span>
        {detail && <span className="now-detail"> — {detail}</span>}
        <span className="now-place"> · {place}</span>
      </>
    );
  } else {
    nowPlaying = <span className="now-place">Stopped</span>;
  }

  return (
    <div className="deck-row main-row" role="group" aria-label="Main">
      <span className="deck-label">Main</span>
      <div className="deck-buttons">
        <button
          type="button"
          className="play"
          onClick={() => playPause(startAt)}
          disabled={state === "stopped" && !hasTracks}
          aria-label={state === "playing" ? "Pause" : "Play"}
          title={
            state === "stopped" ? "Play from the selected track or tanda, or from the start" : ""
          }
        >
          {state === "playing" ? "⏸" : "▶"}
        </button>
        <button
          type="button"
          className="fade"
          onClick={() => transport("fadeCortina")}
          disabled={!cortinaPlaying || playback?.fading}
          title={`Fade out over ${fadeSeconds} s, then 1 s of silence, then the next tanda`}
        >
          {playback?.fading ? "Fading…" : "Fade cortina"}
        </button>
      </div>
      <div className="deck-info">
        <div className="now-playing" role="status" aria-label="Now playing">
          {nowPlaying}
        </div>
        <div className="up-next">
          {next && (
            <>
              Next: {describeItem(view, next).title}{" "}
              <span className="now-place">({describeItem(view, next).place})</span>
            </>
          )}
          {playback?.notice && <span className="player-notice">{playback.notice}</span>}
        </div>
      </div>
      <VolumeSlider role="main" label="Main volume" />
      <DevicePicker
        role="main"
        label="Main output"
        devices={devices}
        locked={state === "playing"}
      />
      <SeekSlider
        label="Position"
        path={current?.path ?? first?.path ?? null}
        positionMs={current ? current.positionMs : null}
        durationMs={current?.durationMs ?? first?.durationMs ?? null}
        playing={state === "playing"}
        disabled={!current}
        onSeek={seek}
        fade={
          playback && current?.cortina
            ? { ms: playback.fadeMs, span: playback.fade ?? null, at: playback.fadeAtMs ?? null }
            : null
        }
      />
    </div>
  );
}

function PreviewRow({
  preview,
  view,
  devices,
}: {
  preview: PreviewView | null;
  view: MilongaView | null;
  devices: AudioDevicesView | null;
}) {
  const { previewPlayPause, previewSeek, previewStop } = usePlayerStore.getState();
  const mainPlaying = usePlayerStore((s) => s.playback?.state === "playing");
  // Open at each start; never saved (the owner's, 2026-12-25).
  const [folded, setFolded] = useState(false);

  // A preview starting (another file's, or one after none) opens the row,
  // to show it (the owner's, 2026-12-25), as does a notice (its device
  // lost): neither goes unseen. Folding it while one plays leaves it folded.
  const path = preview?.path ?? null;
  const notice = preview?.notice ?? null;
  const [last, setLast] = useState({ path, notice });
  if (path !== last.path || notice !== last.notice) {
    setLast({ path, notice });
    if ((path !== null && path !== last.path) || (notice !== null && notice !== last.notice)) {
      setFolded(false);
    }
  }

  const label = (
    <button
      type="button"
      className="deck-label deck-fold"
      aria-expanded={!folded}
      title={folded ? "Show the preview's controls" : "Fold the preview's controls away"}
      onClick={() => setFolded((shown) => !shown)}
    >
      <span aria-hidden="true">{folded ? "▸" : "▾"}</span> Preview
    </button>
  );
  // The label first in both, so the focus stays on it as the row folds.
  if (folded) {
    return (
      <div className="deck-row preview-row folded" role="group" aria-label="Preview">
        {label}
        {/* Its EQ button stays, in its place: it turns red when the sound clips. */}
        <div className="volume">
          <EqButton role="preview" />
        </div>
      </div>
    );
  }

  return (
    <div className="deck-row preview-row" role="group" aria-label="Preview">
      {label}
      <div className="deck-buttons">
        <button
          type="button"
          className="play"
          onClick={previewPlayPause}
          disabled={!preview}
          aria-label={preview?.paused ? "Resume preview" : "Pause preview"}
        >
          {preview && !preview.paused ? "⏸" : "▶"}
        </button>
        <button type="button" onClick={previewStop} disabled={!preview} aria-label="Stop preview">
          ⏹
        </button>
      </div>
      <div className="deck-info">
        {preview ? (
          <span className="now-title" title={preview.path}>
            🎧 {titleForPath(view, preview.path)}
          </span>
        ) : (
          <span className="now-place">Preview: click 🎧 on a track</span>
        )}
        {preview?.notice && <span className="player-notice">{preview.notice}</span>}
      </div>
      <VolumeSlider role="preview" label="Preview volume" />
      <DevicePicker
        role="preview"
        label="Preview output"
        devices={devices}
        locked={false}
        // Not the main's device while the music plays: the dancers would
        // hear the previews (the owner's rule, 2026-12-27; Rust refuses it).
        blocked={mainPlaying ? (devices?.sameAsMain ?? []) : []}
      />
      <SeekSlider
        label="Preview position"
        path={preview?.path ?? null}
        positionMs={preview ? preview.positionMs : null}
        durationMs={preview?.durationMs ?? null}
        playing={!!preview && !preview.paused}
        disabled={!preview}
        onSeek={previewSeek}
      />
    </div>
  );
}

/**
 * An output's position: the track's waveform (`path`'s), with the time
 * played on the left and the time left and the length on the right (as in
 * the owner's mockup, 2026-12-23). A slider over the waveform, unseen but
 * for its focus, takes the clicks, drags and keys: it follows the playing
 * position; while the DJ drags it, the waveform shows the drag instead,
 * and it seeks once, on release (shown there until Rust's next report). `positionMs` null: nothing plays, and the
 * waveform (of the track Play starts with, if any) has no playhead.
 */
function SeekSlider({
  label,
  path,
  positionMs,
  durationMs,
  playing,
  disabled,
  onSeek,
  fade = null,
}: {
  label: string;
  path: string | null;
  positionMs: number | null;
  durationMs: number | null;
  playing: boolean;
  disabled: boolean;
  onSeek: (ms: number) => void;
  /** A cortina playing or paused: its fade's band (`WaveformCanvas`). */
  fade?: Fade | null;
}) {
  const waveform = useWaveform(path);
  const [scrub, setScrub] = useState<number | null>(null);
  // A seek sent: where to, the report it was sent after, and the track.
  // Until Rust reports anew, the playhead stays where it was dropped,
  // rather than flashing back; then it's forgotten (Rust tells the page
  // once a second, so a later report, of this track or another, may say
  // the same position again: it mustn't show the old drop then).
  const [seeked, setSeeked] = useState<{
    to: number;
    after: number | null;
    path: string | null;
  } | null>(null);
  const waiting = seeked !== null && positionMs === seeked.after && path === seeked.path;
  if (seeked && !waiting) setSeeked(null);
  const reported = waiting ? seeked.to : positionMs;
  const shown = scrub ?? reported ?? 0;
  const max = durationMs ?? 0;
  const commit = () => {
    if (scrub !== null) {
      onSeek(scrub);
      setSeeked({ to: scrub, after: positionMs, path });
    }
    setScrub(null);
  };
  // In whole seconds, as shown: the time played and the time left add up
  // to the length shown.
  const left = Math.max(0, Math.round(max / 1000) - Math.round(shown / 1000)) * 1000;

  return (
    <div className="seek">
      <span className="seek-time seek-played">
        {disabled ? (path ? formatDuration(0) : "") : formatDuration(shown)}
      </span>
      <div className="seek-wave">
        <WaveformCanvas
          waveform={waveform}
          positionMs={disabled ? null : shown}
          durationMs={durationMs}
          playing={playing && scrub === null && !disabled}
          fade={fade}
        />
        <input
          type="range"
          aria-label={label}
          aria-valuetext={`${formatDuration(shown)} of ${formatDuration(durationMs)}`}
          min={0}
          max={max}
          step={1000}
          value={shown}
          disabled={disabled || max === 0}
          onChange={(e) => setScrub(Number(e.target.value))}
          onPointerUp={commit}
          onKeyUp={commit}
        />
      </div>
      <span className="seek-time seek-total" title="Time left · length">
        {disabled || durationMs === null
          ? path && durationMs !== null
            ? formatDuration(durationMs)
            : ""
          : `−${formatDuration(left)} · ${formatDuration(durationMs)}`}
      </span>
    </div>
  );
}

/**
 * An output's volume, 0 to 100%. It changes the sound as the DJ drags (the
 * deck glides to each new volume, so it never clicks), and is remembered
 * between launches. 100% plays the files as recorded. The output's EQ
 * button is on its left.
 */
function VolumeSlider({ role, label }: { role: OutputRole; label: string }) {
  const volume = usePlayerStore((s) => s.volumes?.[role] ?? null);
  const { setVolume } = usePlayerStore.getState();
  const shown = volume ?? 100;
  const icon = shown === 0 ? "🔇" : shown < 50 ? "🔉" : "🔊";
  return (
    <div className="volume">
      <EqButton role={role} />
      <span className="volume-icon" aria-hidden="true" title={`${label}: ${shown}%`}>
        {icon}
      </span>
      <input
        type="range"
        aria-label={label}
        aria-valuetext={`${shown}%`}
        title={`${label}: ${shown}%`}
        min={0}
        max={100}
        step={1}
        value={shown}
        disabled={volume === null}
        style={{ "--played": `${shown}%` } as React.CSSProperties}
        onChange={(e) => void setVolume(role, Number(e.target.value))}
      />
    </div>
  );
}

const DEFAULT_DEVICE = "";

/**
 * An output's device. `locked` while the music plays (switching would cut
 * it); `blocked`: choices shown but grayed out (`null`: the system default).
 * Outlined while both outputs share a device.
 */
function DevicePicker({
  role,
  label,
  devices,
  locked,
  blocked = [],
}: {
  role: OutputRole;
  label: string;
  devices: AudioDevicesView | null;
  locked: boolean;
  blocked?: (string | null)[];
}) {
  const { setDevice, refreshDevices } = usePlayerStore.getState();
  const chosen = devices ? devices[role] : null;
  // Unlocked (the music paused) with the pointer already on it: a locked
  // picker may not have heard the pointer arrive.
  useEffect(() => {
    if (!locked) void refreshDevices();
  }, [locked, refreshDevices]);
  const known = devices?.devices.some((d) => d.id === chosen) ?? false;
  // On the system default: the device it is for this output (on Windows an
  // open output stays where it opened when the default changes). Else where
  // choosing it would open.
  const playingOn = role === "main" ? devices?.mainOn : devices?.previewOn;
  const defaultName = (chosen === null ? playingOn : null) ?? devices?.defaultName;
  return (
    <select
      className={devices?.shared ? "device-picker shared" : "device-picker"}
      aria-label={label}
      value={chosen ?? DEFAULT_DEVICE}
      disabled={!devices || locked}
      title={
        locked
          ? "Pause the music to change the main output"
          : blocked.length > 0
            ? `${label}: not the main output's device while the music plays`
            : label
      }
      onChange={(e) => setDevice(role, e.target.value === DEFAULT_DEVICE ? null : e.target.value)}
      // A device plugged in since the list was read: asked for as the
      // pointer arrives (or the keyboard does), so it's there by the click
      // (a native menu takes its options as it opens).
      onPointerEnter={() => void refreshDevices()}
      onFocus={() => void refreshDevices()}
    >
      <option value={DEFAULT_DEVICE} disabled={blocked.includes(null)}>
        {defaultName ? `System default (${defaultName})` : "System default"}
      </option>
      {devices?.devices.map((d) => (
        <option key={d.id} value={d.id} disabled={blocked.includes(d.id)}>
          {d.name}
        </option>
      ))}
      {chosen !== null && !known && <option value={chosen}>(not connected)</option>}
    </select>
  );
}
