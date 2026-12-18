import { useEffect, useState } from "react";
import type { AudioDevicesView } from "../ipc/bindings/AudioDevicesView";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { OutputRole } from "../ipc/bindings/OutputRole";
import type { PlaybackView } from "../ipc/bindings/PlaybackView";
import type { PreviewView } from "../ipc/bindings/PreviewView";
import type { PlayPos } from "../ipc/bindings/PlayPos";
import { formatDuration } from "../shared/duration";
import { describeItem, titleForPath } from "./nowPlaying";
import { usePlayerStore } from "./playerStore";
import "./player.css";

/**
 * The bar at the bottom of the window: one row per output, laid out alike so
 * they line up. Main (the speakers): play/pause, fade cortina, what's
 * playing and what's next, position, device. Preview (headphones): the same,
 * with stop instead of fade.
 *
 * `view` names what's playing; `startAt` is where Play starts when nothing is
 * playing. They come from the milonga editor, so the player doesn't depend on it.
 */
export function PlayerBar({ view, startAt }: { view: MilongaView | null; startAt: PlayPos }) {
  const playback = usePlayerStore((s) => s.playback);
  const preview = usePlayerStore((s) => s.preview);
  const devices = usePlayerStore((s) => s.devices);
  const error = usePlayerStore((s) => s.error);

  // Playback state comes from Rust: fetch it, then follow its events.
  useEffect(() => {
    let cancelled = false;
    let stop: (() => void) | undefined;
    void usePlayerStore
      .getState()
      .start()
      .then((fn) => {
        if (cancelled) fn();
        else stop = fn;
      });
    return () => {
      cancelled = true;
      stop?.();
    };
  }, []);

  return (
    <section className="player-bar" aria-label="Player">
      <MainRow playback={playback} view={view} devices={devices} startAt={startAt} />
      <PreviewRow preview={preview} view={view} devices={devices} />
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
      <SeekSlider
        label="Position"
        positionMs={current?.positionMs ?? 0}
        durationMs={current?.durationMs ?? null}
        disabled={!current}
        onSeek={seek}
      />
      <VolumeSlider role="main" label="Main volume" />
      <DevicePicker
        role="main"
        label="Main output"
        devices={devices}
        locked={state === "playing"}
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

  return (
    <div className="deck-row preview-row" role="group" aria-label="Preview">
      <span className="deck-label">Preview</span>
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
      <SeekSlider
        label="Preview position"
        positionMs={preview?.positionMs ?? 0}
        durationMs={preview?.durationMs ?? null}
        disabled={!preview}
        onSeek={previewSeek}
      />
      <VolumeSlider role="preview" label="Preview volume" />
      <DevicePicker role="preview" label="Preview output" devices={devices} locked={false} />
    </div>
  );
}

/**
 * A position slider with the time on either side. It follows the playing
 * position; while the DJ drags it, it shows the drag instead, and seeks once,
 * on release. The time on the right is the track's length, or, clicked, the
 * time left, counting down (the owner's wish, 2026-12-18); clicked again,
 * the length.
 */
function SeekSlider({
  label,
  positionMs,
  durationMs,
  disabled,
  onSeek,
}: {
  label: string;
  positionMs: number;
  durationMs: number | null;
  disabled: boolean;
  onSeek: (ms: number) => void;
}) {
  const [scrub, setScrub] = useState<number | null>(null);
  const [timeLeft, setTimeLeft] = useState(false);
  const shown = scrub ?? positionMs;
  const max = durationMs ?? 0;
  const commit = () => {
    if (scrub !== null) onSeek(scrub);
    setScrub(null);
  };
  // In whole seconds, as shown: the time played and the time left add up
  // to the length shown.
  const left = Math.max(0, Math.round((durationMs ?? 0) / 1000) - Math.round(shown / 1000)) * 1000;
  // The played part is filled in: the CSS reads this percentage.
  const played = max > 0 ? Math.min(100, (shown / max) * 100) : 0;

  return (
    <div className="seek">
      <span className="seek-time">{disabled ? "" : formatDuration(shown)}</span>
      <input
        type="range"
        aria-label={label}
        min={0}
        max={max}
        step={1000}
        value={shown}
        disabled={disabled || max === 0}
        style={{ "--played": `${played}%` } as React.CSSProperties}
        onChange={(e) => setScrub(Number(e.target.value))}
        onPointerUp={commit}
        onKeyUp={commit}
      />
      {disabled || durationMs === null ? (
        <span className="seek-time">{disabled ? "" : formatDuration(durationMs)}</span>
      ) : (
        <button
          type="button"
          className="seek-time seek-time-toggle"
          // Says what it shows (its text changes): "Length 3:00", "Time left 1:59".
          aria-label={
            timeLeft ? `Time left ${formatDuration(left)}` : `Length ${formatDuration(durationMs)}`
          }
          title={timeLeft ? "Time left: click for the length" : "Length: click for the time left"}
          onClick={() => setTimeLeft((on) => !on)}
        >
          {timeLeft ? `−${formatDuration(left)}` : formatDuration(durationMs)}
        </button>
      )}
    </div>
  );
}

/**
 * An output's volume, 0 to 100%. It changes the sound as the DJ drags (the
 * deck glides to each new volume, so it never clicks), and is remembered
 * between launches. 100% plays the files as recorded.
 */
function VolumeSlider({ role, label }: { role: OutputRole; label: string }) {
  const volume = usePlayerStore((s) => s.volumes?.[role] ?? null);
  const { setVolume } = usePlayerStore.getState();
  const shown = volume ?? 100;
  const icon = shown === 0 ? "🔇" : shown < 50 ? "🔉" : "🔊";
  return (
    <div className="volume" title={`${label}: ${shown}%`}>
      <span className="volume-icon" aria-hidden="true">
        {icon}
      </span>
      <input
        type="range"
        aria-label={label}
        aria-valuetext={`${shown}%`}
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

/** An output's device. `locked` while the music plays (switching would cut it). */
function DevicePicker({
  role,
  label,
  devices,
  locked,
}: {
  role: OutputRole;
  label: string;
  devices: AudioDevicesView | null;
  locked: boolean;
}) {
  const { setDevice, refreshDevices } = usePlayerStore.getState();
  const chosen = devices ? devices[role] : null;
  // Unlocked (the music paused) with the pointer already on it: a locked
  // picker may not have heard the pointer arrive.
  useEffect(() => {
    if (!locked) void refreshDevices();
  }, [locked, refreshDevices]);
  const known = devices?.devices.some((d) => d.id === chosen) ?? false;
  return (
    <select
      className="device-picker"
      aria-label={label}
      value={chosen ?? DEFAULT_DEVICE}
      disabled={!devices || locked}
      title={locked ? "Pause the music to change the main output" : label}
      onChange={(e) => setDevice(role, e.target.value === DEFAULT_DEVICE ? null : e.target.value)}
      // A device plugged in since the list was read: asked for as the
      // pointer arrives (or the keyboard does), so it's there by the click
      // (a native menu takes its options as it opens).
      onPointerEnter={() => void refreshDevices()}
      onFocus={() => void refreshDevices()}
    >
      <option value={DEFAULT_DEVICE}>System default</option>
      {devices?.devices.map((d) => (
        <option key={d.id} value={d.id}>
          {d.name}
        </option>
      ))}
      {chosen !== null && !known && <option value={chosen}>(not connected)</option>}
    </select>
  );
}
