import { emit } from "@tauri-apps/api/event";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import type { AudioDevicesView } from "../ipc/bindings/AudioDevicesView";
import type { PlaybackView } from "../ipc/bindings/PlaybackView";
import type { PlayPos } from "../ipc/bindings/PlayPos";
import type { PreviewView } from "../ipc/bindings/PreviewView";
import { initialMilongaState, useMilongaStore } from "../milonga/milongaStore";
import { fakeBackend, makeTanda, makeTrackView, makeView } from "../test/milonga";
import { displayHandlers } from "../test/display";
import { DEVICES, makePlayback, nowPlaying, playerHandlers, started } from "../test/player";
import { settingsHandlers } from "../test/settings";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { libraryHandlers } from "../test/library";
import {
  initialPlayerState,
  updateKeptStore,
  usePlayerStore,
  type PlayerState,
} from "./playerStore";

// Native drag and drop and window events need a real Tauri window.
vi.mock("../ipc/fileDrop", () => ({ onFileDrop: async () => () => {} }));
vi.mock("../ipc/window", () => ({ onCloseRequested: async () => () => {} }));

const view = makeView({
  tandas: [
    makeTanda(["Recuerdo", "La yumba"]),
    makeTanda(["Bahía Blanca"], { orchestra: "Carlos Di Sarli" }),
  ],
  cortinas: [makeTrackView({ title: "Fly me to the moon", orchestra: "Frank Sinatra" })],
});

const playing = (overrides: Partial<PlaybackView> = {}) =>
  makePlayback({ state: "playing", ...overrides });

type Handlers = Parameters<typeof fakeBackend>[0];

async function setup(handlers: Handlers = {}) {
  const user = userEvent.setup();
  const calls = fakeBackend({
    app_version: () => "0.0.0",
    milonga_view: () => view,
    // Nothing left unsaved by an earlier run.
    recovery_offer: () => null,
    ...playerHandlers(),
    ...displayHandlers(),
    ...settingsHandlers(),
    ...libraryHandlers(),
    ...handlers,
  });
  render(<App />);
  await screen.findByRole("region", { name: "Tanda 1" });
  await screen.findByLabelText("Main output");
  return { user, calls };
}

const bar = () => within(screen.getByRole("region", { name: "Player" }));
const panel = () => within(screen.getByRole("complementary", { name: "Details" }));
const row = (title: string) =>
  within(screen.getByRole("table", { name: "Tanda 1 tracks" }))
    .getByText(title)
    .closest("tr") as HTMLElement;

/** Rust reports a change in the main output. */
const rustSends = (playback: PlaybackView) => act(() => emit("playback", playback));

const sent = (calls: ReturnType<typeof fakeBackend>, cmd: string) =>
  calls.filter((c) => c.cmd === cmd).map((c) => c.args);

describe("the player bar", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    usePlayerStore.setState(initialPlayerState);
    usePreferencesStore.setState(initialPreferencesState);
  });

  it("plays from a double-clicked track, as Play from here does, even while another plays", async () => {
    const { user, calls } = await setup({
      playback_play_from: ({ at }) => playing({ current: nowPlaying(at as PlayPos) }),
    });
    await user.dblClick(row("La yumba"));
    expect(sent(calls, "playback_play_from")).toEqual([
      { at: { kind: "track", tanda: 0, index: 1 } },
    ]);
    expect(row("La yumba")).toHaveAttribute("aria-current", "true");
    // The side panel shows the track now playing.
    expect(panel().getByRole("heading", { name: "La yumba" })).toBeInTheDocument();

    await user.dblClick(row("Recuerdo"));
    expect(sent(calls, "playback_play_from")).toEqual([
      { at: { kind: "track", tanda: 0, index: 1 } },
      { at: { kind: "track", tanda: 0, index: 0 } },
    ]);
    expect(panel().getByRole("heading", { name: "Recuerdo" })).toBeInTheDocument();
    // The playing track again: it starts over, as Play from here would.
    await user.dblClick(row("Recuerdo"));
    expect(sent(calls, "playback_play_from")).toHaveLength(3);
  });

  it("doesn't select the word under a double-click that plays", async () => {
    await setup();
    // fireEvent returns false when the browser's default (selecting) was cancelled.
    const press = (clicks: number) => fireEvent.mouseDown(row("Recuerdo"), { detail: clicks });
    expect(press(1)).toBe(true);
    expect(press(2)).toBe(false);

    // Turned off, a double-click selects text as usual.
    await act(() => usePreferencesStore.getState().change({ doubleClickToPlay: false }));
    expect(press(2)).toBe(true);
  });

  it("plays from a cortina when it's double-clicked, not from its buttons", async () => {
    const { user, calls } = await setup({
      playback_play_from: ({ at }) => playing({ current: nowPlaying(at as PlayPos) }),
      preview_play: () => started(null),
    });
    const cortina = screen.getByRole("group", { name: "Cortina 1" });
    await user.dblClick(within(cortina).getByText(/Fly me to the moon/));
    expect(sent(calls, "playback_play_from")).toEqual([{ at: { kind: "cortina", slot: 0 } }]);
    expect(panel().getByRole("heading", { name: "Cortina 1" })).toBeInTheDocument();
    await user.dblClick(within(cortina).getByRole("button", { name: "Preview cortina 1" }));
    expect(sent(calls, "playback_play_from")).toHaveLength(1);

    await act(() => usePreferencesStore.getState().change({ doubleClickToPlay: false }));
    await user.dblClick(within(cortina).getByText(/Fly me to the moon/));
    expect(sent(calls, "playback_play_from")).toHaveLength(1);
  });

  it("doesn't play from a double-click when it's turned off, on a missing track, or on 🎧", async () => {
    const withMissing = makeView({
      tandas: [
        {
          ...makeTanda(["La yumba", "Gone"]),
          tracks: [makeTrackView({ title: "La yumba" }), makeTrackView({ title: "Gone" }, true)],
        },
      ],
    });
    const { user, calls } = await setup({
      milonga_view: () => withMissing,
      preview_play: () => started(null),
      playback_play_from: () => playing(),
    });
    await user.dblClick(screen.getByText("Gone"));
    await user.dblClick(screen.getByRole("button", { name: "Preview La yumba" }));
    // 🎧 does its own job (here it previews twice: the fake never says it's previewing).
    expect(sent(calls, "preview_play")).toHaveLength(2);
    expect(sent(calls, "playback_play_from")).toEqual([]);

    await act(() => usePreferencesStore.getState().change({ doubleClickToPlay: false }));
    await user.dblClick(screen.getByText("La yumba"));
    expect(sent(calls, "playback_play_from")).toEqual([]);
  });

  it("plays from the selected track, and shows it playing", async () => {
    const at = { kind: "track", tanda: 0, index: 1 } as const;
    const { user, calls } = await setup({
      playback_play_from: () => playing({ current: nowPlaying(at) }),
    });
    expect(bar().getByRole("status", { name: "Now playing" })).toHaveTextContent("Stopped");

    await user.click(screen.getByText("La yumba"));
    await user.click(bar().getByRole("button", { name: "Play" }));

    expect(sent(calls, "playback_play_from")).toEqual([{ at }]);
    const now = bar().getByRole("status", { name: "Now playing" });
    expect(now).toHaveTextContent("La yumba");
    expect(now).toHaveTextContent("Tanda 1, track 2");
    expect(bar().getByRole("button", { name: "Pause" })).toBeInTheDocument();
    expect(row("La yumba")).toHaveAttribute("aria-current", "true");
    expect(row("Recuerdo")).not.toHaveAttribute("aria-current");
  });

  it("plays from the start when nothing is selected", async () => {
    const { user, calls } = await setup({ playback_play_from: () => playing() });
    await user.click(bar().getByRole("button", { name: "Play" }));
    expect(sent(calls, "playback_play_from")).toEqual([
      { at: { kind: "track", tanda: 0, index: 0 } },
    ]);
  });

  it("follows what Rust reports: position, what's next, and skipped files", async () => {
    await setup();
    await rustSends(
      playing({
        current: nowPlaying({ kind: "track", tanda: 0, index: 1 }, 61_000),
        next: nowPlaying({ kind: "cortina", slot: 0 }),
        notice: "Skipped “x.mp3”: the file is missing",
      }),
    );
    const now = bar().getByRole("status", { name: "Now playing" });
    const position = bar().getByRole("slider", { name: "Position" });
    expect(position).toHaveValue("61000");
    expect(position.closest(".seek")).toHaveTextContent("1:01−1:59 · 3:00");
    expect(bar().getByText(/Next: Fly me to the moon/)).toHaveTextContent("(Cortina 1)");
    expect(bar().getByText("Skipped “x.mp3”: the file is missing")).toBeInTheDocument();

    await rustSends(playing({ next: nowPlaying({ kind: "cortina", slot: 0 }) }));
    expect(now).toHaveTextContent("Silence before the next track");
  });

  it("shows the time played, the time left and the length, following a drag", async () => {
    const { calls } = await setup();
    const at = { kind: "track", tanda: 0, index: 1 } as const;
    await rustSends(playing({ current: nowPlaying(at, 61_000) }));
    const position = bar().getByRole("slider", { name: "Position" });
    const seek = position.closest(".seek");
    expect(seek).toHaveTextContent("1:01−1:59 · 3:00");
    expect(position).toHaveAttribute("aria-valuetext", "1:01 of 3:00");
    await rustSends(playing({ current: nowPlaying(at, 62_000) }));
    expect(seek).toHaveTextContent("1:02−1:58 · 3:00");
    fireEvent.change(position, { target: { value: "120000" } });
    expect(seek).toHaveTextContent("2:00−1:00 · 3:00");
    // Its waveform, asked of Rust.
    expect(sent(calls, "waveform")).toContainEqual({ path: nowPlaying(at).path });
  });

  it("stopped, shows the track Play starts with, and its length", async () => {
    const { calls } = await setup();
    const now = bar().getByRole("status", { name: "Now playing" });
    expect(now).toHaveTextContent(/^Stopped · Play starts with /);
    const first = view.tandas[0].tracks[0].track;
    expect(now).toHaveTextContent(first.title);
    const position = bar().getByRole("slider", { name: "Position" });
    expect(position).toBeDisabled();
    await waitFor(() => expect(sent(calls, "waveform")).toContainEqual({ path: first.path }));
  });

  it("warns across the window when the app stopped following playback, saying what to do", async () => {
    await setup();
    await rustSends(playing({ current: nowPlaying({ kind: "track", tanda: 0, index: 0 }) }));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    await rustSends(playing({ behind: true }));
    const banner = screen.getByRole("alert");
    expect(banner).toHaveTextContent("Something went wrong inside DJ Milongón.");
    expect(banner).toHaveTextContent("if it doesn't, press Play");
    expect(banner).toHaveTextContent("save your milonga and restart the app");
    // Not squeezed into the player bar: above the milonga.
    expect(bar().queryByRole("alert")).not.toBeInTheDocument();
  });

  it("hides the warning when asked, until the app falls behind again after a restart", async () => {
    const { user } = await setup();
    await rustSends(playing({ behind: true }));
    await user.click(screen.getByRole("button", { name: "Hide" }));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    // Rust keeps saying so (until a restart): it stays hidden.
    await rustSends(playing({ behind: true }));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("warns across the window when a command failed inside the app, saying what to do", async () => {
    const { user } = await setup();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    await act(() => emit("problem"));
    const banner = screen.getByRole("alert");
    expect(banner).toHaveTextContent(
      "Something went wrong inside DJ Milongón, and what you just did may not have worked.",
    );
    expect(banner).toHaveTextContent("Save your milonga if you can, then restart the app.");
    // Hidden, then a new failure: shown again, as it's news.
    await user.click(screen.getByRole("button", { name: "Hide" }));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    await act(() => emit("problem"));
    expect(screen.getByRole("alert")).toBeInTheDocument();
  });

  it("gives the playback warning when playback fell behind too", async () => {
    const { user } = await setup();
    await act(() => emit("problem"));
    await rustSends(playing({ behind: true }));
    expect(screen.getByRole("alert")).toHaveTextContent("if it doesn't, press Play");
    // Hiding it hides both; the playback warning stays hidden.
    await user.click(screen.getByRole("button", { name: "Hide" }));
    await rustSends(playing({ behind: true }));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("shows where the problem log is, in Settings", async () => {
    const { user } = await setup();
    await rustSends(playing({ behind: true }));
    await user.click(screen.getByRole("button", { name: "Where's the log?" }));
    const settings = await screen.findByRole("dialog", { name: "Settings" });
    const section = within(settings).getByRole("region", { name: "Problem log" });
    expect(await within(section).findByText("/logs/dj-milongon/problems.log")).toBeInTheDocument();
    expect(section).toHaveFocus();
    expect(section).toHaveClass("highlighted");

    // Opened any other way (the menu, ⌘,): as usual, nothing highlighted.
    await user.click(within(settings).getByRole("button", { name: "Done" }));
    await act(() => emit("open-settings"));
    const again = within(await screen.findByRole("dialog", { name: "Settings" }));
    const plain = again.getByRole("region", { name: "Problem log" });
    expect(await within(plain).findByText("/logs/dj-milongon/problems.log")).toBeInTheDocument();
    expect(plain).not.toHaveClass("highlighted");
    expect(plain).not.toHaveFocus();
    expect(again.getByRole("button", { name: "Done" })).toHaveFocus();
  });

  it("moves within the track by dragging the position slider", async () => {
    const { calls } = await setup({
      playback_seek: (args) =>
        playing({
          current: nowPlaying({ kind: "track", tanda: 0, index: 0 }, args.ms as number),
        }),
    });
    const position = bar().getByRole("slider", { name: "Position" });
    expect(position).toBeDisabled();

    await rustSends(playing({ current: nowPlaying({ kind: "track", tanda: 0, index: 0 }) }));
    expect(position).toBeEnabled();
    fireEvent.change(position, { target: { value: "90000" } });
    expect(position.closest(".seek")).toHaveTextContent("1:30", { normalizeWhitespace: true });
    fireEvent.pointerUp(position);
    await waitFor(() => expect(sent(calls, "playback_seek")).toEqual([{ ms: 90_000 }]));
    expect(position).toHaveValue("90000");
  });

  it("after a seek, stays where it was dropped until Rust reports anew", async () => {
    const at = { kind: "track", tanda: 0, index: 0 } as const;
    // Rust answers before the deck has moved: the old position still.
    await setup({ playback_seek: () => playing({ current: nowPlaying(at, 10_000) }) });
    await rustSends(playing({ current: nowPlaying(at, 10_000) }));
    const position = bar().getByRole("slider", { name: "Position" });
    fireEvent.change(position, { target: { value: "90000" } });
    fireEvent.pointerUp(position);
    await act(async () => {});
    expect(position).toHaveValue("90000");
    await rustSends(playing({ current: nowPlaying(at, 91_000) }));
    expect(position).toHaveValue("91000");

    // The next track, at the second the seek was made at: its own place,
    // not where the playhead was dropped then.
    const next = { kind: "track", tanda: 0, index: 1 } as const;
    await rustSends(playing({ current: nowPlaying(next, 0) }));
    await rustSends(playing({ current: nowPlaying(next, 10_000) }));
    expect(position).toHaveValue("10000");
  });

  it("pauses and resumes; there is no stop", async () => {
    const { user, calls } = await setup({
      playback_transport: (args) =>
        playing({ state: args.action === "pause" ? "paused" : "playing" }),
    });
    await rustSends(playing({ current: nowPlaying({ kind: "track", tanda: 0, index: 0 }) }));

    await user.click(bar().getByRole("button", { name: "Pause" }));
    await user.click(bar().getByRole("button", { name: "Play" }));
    expect(sent(calls, "playback_transport")).toEqual([{ action: "pause" }, { action: "resume" }]);
    expect(bar().queryByRole("button", { name: "Stop" })).not.toBeInTheDocument();
  });

  it("fades only a playing cortina", async () => {
    const cortina = nowPlaying({ kind: "cortina", slot: 0 });
    const { user, calls } = await setup({
      playback_transport: () => playing({ current: cortina, fading: true }),
    });
    await rustSends(playing({ current: nowPlaying({ kind: "track", tanda: 0, index: 0 }) }));
    expect(bar().getByRole("button", { name: "Fade cortina" })).toBeDisabled();

    await rustSends(playing({ current: cortina }));
    expect(screen.getByRole("group", { name: "Cortina 1" })).toHaveAttribute(
      "aria-current",
      "true",
    );
    await user.click(bar().getByRole("button", { name: "Fade cortina" }));
    expect(sent(calls, "playback_transport")).toEqual([{ action: "fadeCortina" }]);
    expect(bar().getByRole("button", { name: "Fading…" })).toBeDisabled();
  });

  it("clears the disconnected message as soon as the device is back", async () => {
    const lost =
      "The output device was disconnected. Reconnect it and press ▶, or choose another device.";
    const { user } = await setup({
      playback_transport: () => {
        throw "the output device is disconnected: reconnect it, or choose another device";
      },
    });
    await rustSends(playing({ state: "paused", notice: lost }));
    expect(bar().getByText(lost)).toBeInTheDocument();
    await user.click(bar().getByRole("button", { name: "Play" }));
    expect(await bar().findByRole("alert")).toHaveTextContent("disconnected");

    // Plugged back in: Rust reopens it, paused, and says so.
    await rustSends(playing({ state: "paused" }));
    await act(() => emit("output-back", "main"));
    expect(bar().queryByRole("alert")).not.toBeInTheDocument();
    expect(bar().queryByText(lost)).not.toBeInTheDocument();
  });

  it("shows why something can't play", async () => {
    const { user } = await setup({
      playback_play_from: () => {
        throw "can't play “Recuerdo.mp3”: the file is missing";
      },
    });
    await user.click(bar().getByRole("button", { name: "Play" }));
    expect(await bar().findByRole("alert")).toHaveTextContent(
      "can't play “Recuerdo.mp3”: the file is missing",
    );
  });
});

/** The preview Rust reports for `path`. */
const previewing = (path: string, overrides: Partial<PreviewView> = {}): PreviewView => ({
  path,
  paused: false,
  positionMs: 0,
  durationMs: 181_000,
  notice: null,
  ...overrides,
});

describe("preview", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    usePlayerStore.setState(initialPlayerState);
  });

  it("folds its row to a strip, keeping its EQ button, saved nowhere", async () => {
    const { user, calls } = await setup();
    const fold = bar().getByRole("button", { name: "Preview" });
    expect(fold).toHaveAttribute("aria-expanded", "true");
    expect(bar().getByRole("slider", { name: "Preview position" })).toBeInTheDocument();
    await user.click(fold);
    expect(fold).toHaveAttribute("aria-expanded", "false");
    expect(fold).toHaveFocus();
    expect(bar().queryByRole("slider", { name: "Preview position" })).not.toBeInTheDocument();
    expect(bar().queryByLabelText("Preview volume")).not.toBeInTheDocument();
    // It turns red when the sound clips, so it stays.
    expect(bar().getByRole("button", { name: /^Preview equalizer/ })).toBeInTheDocument();
    expect(sent(calls, "preferences_set")).toEqual([]);
    await user.click(fold);
    expect(bar().getByRole("slider", { name: "Preview position" })).toBeInTheDocument();
  });

  it("opens its folded row when a preview of another file starts, or a notice comes", async () => {
    const { user } = await setup({
      preview_play: (args) => started(previewing(args.path as string)),
    });
    const fold = bar().getByRole("button", { name: "Preview" });
    const rustPreviews = (preview: PreviewView | null) => act(() => emit("preview", preview));
    await user.click(fold);
    await user.click(screen.getByRole("button", { name: "Preview La yumba" }));
    expect(fold).toHaveAttribute("aria-expanded", "true");

    // Folded while it plays: its reports, a pause, leave it folded.
    await user.click(fold);
    await rustPreviews(previewing("/music/La yumba.mp3", { positionMs: 1000 }));
    await rustPreviews(previewing("/music/La yumba.mp3", { positionMs: 2000, paused: true }));
    expect(fold).toHaveAttribute("aria-expanded", "false");

    // Its device lost: the notice opens it.
    await rustPreviews(
      previewing("/music/La yumba.mp3", { paused: true, notice: "The preview device was lost." }),
    );
    expect(fold).toHaveAttribute("aria-expanded", "true");
    expect(bar().getByText("The preview device was lost.")).toBeInTheDocument();

    // The same file again after it stopped: a new preview, which opens it.
    await user.click(fold);
    await rustPreviews(null);
    await rustPreviews(previewing("/music/La yumba.mp3"));
    expect(fold).toHaveAttribute("aria-expanded", "true");
  });

  it("previews a track from its row, without selecting it, then seeks and stops", async () => {
    const { user, calls } = await setup({
      preview_play: (args) => started(previewing(args.path as string)),
      preview_control: (args) =>
        (args.action as { kind: string }).kind === "stop"
          ? null
          : previewing("/music/La yumba.mp3", { positionMs: 60_000 }),
    });

    await user.click(screen.getByRole("button", { name: "Preview La yumba" }));
    expect(sent(calls, "preview_play")).toEqual([
      { path: "/music/La yumba.mp3", allowSameAsMain: false },
    ]);
    const strip = within(bar().getByRole("group", { name: "Preview" }));
    expect(strip.getByText(/La yumba/)).toBeInTheDocument();
    expect(panel().getByText(/Select a track, a tanda header or a cortina/)).toBeInTheDocument();

    const slider = strip.getByRole("slider", { name: "Preview position" });
    fireEvent.change(slider, { target: { value: "60000" } });
    fireEvent.pointerUp(slider);
    await waitFor(() =>
      expect(sent(calls, "preview_control")).toEqual([{ action: { kind: "seek", ms: 60_000 } }]),
    );

    // The row's 🎧 is now 🟥: it stops the preview.
    const stop = screen.getByRole("button", { name: "Stop preview of La yumba" });
    expect(stop).toHaveTextContent("🟥");
    await user.click(stop);
    expect(sent(calls, "preview_control")).toContainEqual({ action: { kind: "stop" } });
    expect(await bar().findByText("Preview: click 🎧 on a track")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Preview La yumba" })).toHaveTextContent("🎧");
  });

  it("pauses and resumes the preview, and stops it from the bar", async () => {
    let paused = false;
    const { user, calls } = await setup({
      preview_play: (args) => started(previewing(args.path as string)),
      preview_control: (args) => {
        const kind = (args.action as { kind: string }).kind;
        if (kind === "stop") return null;
        paused = kind === "pause";
        return previewing("/music/Recuerdo.mp3", { paused });
      },
      preview_resume: () => {
        paused = false;
        return started(previewing("/music/Recuerdo.mp3"));
      },
    });
    await user.click(screen.getByRole("button", { name: "Preview Recuerdo" }));
    const strip = within(bar().getByRole("group", { name: "Preview" }));

    await user.click(strip.getByRole("button", { name: "Pause preview" }));
    await user.click(await strip.findByRole("button", { name: "Resume preview" }));
    await user.click(await strip.findByRole("button", { name: "Pause preview" }));
    await user.click(strip.getByRole("button", { name: "Stop preview" }));

    expect(sent(calls, "preview_control").map((a) => (a.action as { kind: string }).kind)).toEqual([
      "pause",
      "pause",
      "stop",
    ]);
    expect(sent(calls, "preview_resume")).toEqual([{ allowSameAsMain: false }]);
    expect(await bar().findByText("Preview: click 🎧 on a track")).toBeInTheDocument();
  });

  it("says when the preview's device was disconnected, paused where it was", async () => {
    const lost =
      "The preview device was disconnected. Reconnect it and press ▶, or choose another device.";
    const { user } = await setup({
      preview_play: (args) =>
        started(previewing(args.path as string, { paused: true, notice: lost })),
    });
    await user.click(screen.getByRole("button", { name: "Preview Recuerdo" }));
    const strip = within(bar().getByRole("group", { name: "Preview" }));
    expect(await strip.findByText(lost)).toBeInTheDocument();
    expect(strip.getByRole("button", { name: "Resume preview" })).toBeEnabled();
  });

  it("previews a cortina from its slot, and plays or previews it from the side panel", async () => {
    const { user, calls } = await setup({
      preview_play: (args) => started(previewing(args.path as string)),
      playback_play_from: () => playing(),
    });
    const slot = screen.getByRole("group", { name: "Cortina 1" });
    expect(within(slot).queryByRole("button", { name: /Play/ })).not.toBeInTheDocument();
    await user.click(within(slot).getByRole("button", { name: "Preview cortina 1" }));
    expect(panel().getByText(/Select a track/)).toBeInTheDocument(); // previewing doesn't select

    await user.click(slot);
    expect(panel().getByRole("heading", { name: "Cortina 1" })).toBeInTheDocument();
    await user.click(panel().getByRole("button", { name: "▶ Play from here" }));
    expect(sent(calls, "preview_play")).toEqual([
      { path: "/music/Fly me to the moon.mp3", allowSameAsMain: false },
    ]);
    expect(sent(calls, "playback_play_from")).toEqual([{ at: { kind: "cortina", slot: 0 } }]);
    // The preview is still on, so the panel offers to stop it.
    expect(panel().getByRole("button", { name: "Stop preview of cortina 1" })).toBeInTheDocument();
  });

  it("plays and previews from the side panel", async () => {
    const { user, calls } = await setup({
      preview_play: (args) => started(previewing(args.path as string)),
      playback_play_from: () => playing(),
    });
    await user.click(screen.getByText("La yumba"));
    await user.click(panel().getByRole("button", { name: "▶ Play from here" }));
    await user.click(panel().getByRole("button", { name: "Preview La yumba" }));
    await user.click(screen.getByText("Tanda 2"));
    await user.click(panel().getByRole("button", { name: "▶ Play this tanda" }));

    expect(sent(calls, "playback_play_from")).toEqual([
      { at: { kind: "track", tanda: 0, index: 1 } },
      { at: { kind: "track", tanda: 1, index: 0 } },
    ]);
    expect(sent(calls, "preview_play")).toEqual([
      { path: "/music/La yumba.mp3", allowSameAsMain: false },
    ]);
  });
});

describe("output devices", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    usePlayerStore.setState(initialPlayerState);
  });

  it("has a row per output, each with its own controls, position and device", async () => {
    await setup();
    const main = within(bar().getByRole("group", { name: "Main" }));
    const preview = within(bar().getByRole("group", { name: "Preview" }));

    expect(main.getByRole("slider", { name: "Position" })).toBeInTheDocument();
    expect(main.getByRole("button", { name: "Fade cortina" })).toBeInTheDocument();
    expect(main.getByRole("combobox", { name: "Main output" })).toBeInTheDocument();

    expect(preview.getByRole("slider", { name: "Preview position" })).toBeDisabled();
    expect(preview.getByRole("button", { name: "Stop preview" })).toBeDisabled();
    expect(preview.queryByRole("button", { name: "Fade cortina" })).not.toBeInTheDocument();
    expect(preview.getByRole("combobox", { name: "Preview output" })).toBeInTheDocument();
  });

  it("chooses each output's device", async () => {
    // As Rust does: the choice is remembered, and listed with the devices.
    let devices = DEVICES;
    const { user, calls } = await setup({
      audio_devices: () => devices,
      audio_set_device: (args) => {
        devices = { ...DEVICES, preview: args.device as string | null };
        return devices;
      },
    });
    const previewOutput = bar().getByLabelText("Preview output");
    await user.selectOptions(previewOutput, "USB Headphones");
    expect(previewOutput).toHaveValue("coreaudio:usb");
    await user.selectOptions(previewOutput, "System default");
    expect(sent(calls, "audio_set_device")).toEqual([
      { role: "preview", device: "coreaudio:usb" },
      { role: "preview", device: null },
    ]);
  });

  it("lists a device plugged in since, as soon as the pointer reaches the picker", async () => {
    let plugged = false;
    const phones = { id: "coreaudio:phones", name: "Headphones" };
    await setup({
      audio_devices: () =>
        plugged ? { ...DEVICES, devices: [...DEVICES.devices, phones] } : DEVICES,
      playback_transport: () => {
        throw "the output device is disconnected: reconnect it, or choose another device";
      },
    });
    const output = bar().getByLabelText("Main output");
    expect(within(output).queryByRole("option", { name: "Headphones" })).not.toBeInTheDocument();

    // A message in the bar stays: the list's refresh doesn't clear it.
    fireEvent.click(bar().getByRole("button", { name: "Play" }));
    expect(await bar().findByRole("alert")).toBeInTheDocument();

    plugged = true;
    fireEvent.pointerEnter(output);
    expect(await within(output).findByRole("option", { name: "Headphones" })).toBeInTheDocument();
    expect(bar().getByRole("alert")).toBeInTheDocument();

    // From the keyboard too.
    plugged = false;
    fireEvent.focus(output);
    await waitFor(() =>
      expect(within(output).queryByRole("option", { name: "Headphones" })).not.toBeInTheDocument(),
    );
  });

  it("doesn't let a slow list undo a device chosen meanwhile", async () => {
    let answer: (devices: typeof DEVICES) => void = () => {};
    let first = true;
    await setup({
      audio_devices: () => {
        if (first) {
          first = false;
          return DEVICES; // At startup.
        }
        return new Promise((resolve) => (answer = resolve));
      },
      // Rust numbers each view: the choice's is newer than the slow list's.
      audio_set_device: (args) => ({ ...DEVICES, version: 3, main: args.device as string | null }),
    });
    const output = bar().getByLabelText("Main output");
    fireEvent.pointerEnter(output); // Asks for the list: the answer is slow.
    fireEvent.change(output, { target: { value: "coreaudio:usb" } });
    await waitFor(() => expect(output).toHaveValue("coreaudio:usb"));
    // The stale list, saying "System default", and that the outputs shared
    // it then: neither undoes the choice made meanwhile.
    await act(async () => answer({ ...DEVICES, version: 2, shared: "MacBook Speakers" }));
    expect(output).toHaveValue("coreaudio:usb");
    expect(bar().queryByText(/both play on/)).not.toBeInTheDocument();
  });

  it("lists the devices again when one comes back, or the picker unlocks", async () => {
    const phones = { id: "coreaudio:phones", name: "Headphones" };
    let plugged = false;
    let asked = 0;
    await setup({
      audio_devices: () => {
        asked += 1;
        const devices = plugged ? [...DEVICES.devices, phones] : DEVICES.devices;
        return { ...DEVICES, devices, main: phones.id };
      },
    });
    const output = bar().getByLabelText("Main output");
    expect(
      await within(output).findByRole("option", { name: "(not connected)" }),
    ).toBeInTheDocument();

    plugged = true;
    await act(() => emit("output-back", "main"));
    expect(await within(output).findByRole("option", { name: "Headphones" })).toBeInTheDocument();
    expect(
      within(output).queryByRole("option", { name: "(not connected)" }),
    ).not.toBeInTheDocument();

    // Playing locks it; paused again, it asks for the list.
    await rustSends(playing());
    const before = asked;
    await rustSends(playing({ state: "paused" }));
    await waitFor(() => expect(asked).toBeGreaterThan(before));
  });

  it("locks the main output while music plays, but not while paused", async () => {
    await setup();
    expect(bar().getByLabelText("Main output")).toBeEnabled();
    await rustSends(playing());
    expect(bar().getByLabelText("Main output")).toBeDisabled();
    await rustSends(playing({ state: "paused" }));
    expect(bar().getByLabelText("Main output")).toBeEnabled();
  });

  it("keeps a remembered device that isn't connected", async () => {
    await setup({ audio_devices: () => ({ ...DEVICES, main: "coreaudio:gone" }) });
    expect(bar().getByLabelText("Main output")).toHaveDisplayValue("(not connected)");
  });
});

describe("volume", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    usePlayerStore.setState(initialPlayerState);
  });

  const slider = (output: "Main" | "Preview") =>
    within(bar().getByRole("group", { name: output })).getByRole("slider", {
      name: `${output} volume`,
    });
  const move = (output: "Main" | "Preview", value: number) =>
    act(async () => {
      fireEvent.change(slider(output), { target: { value: String(value) } });
    });

  it("shows each output's volume as Rust remembers it, and changes it", async () => {
    let volumes = { main: 80, preview: 35 };
    const { calls } = await setup({
      audio_volumes: () => volumes,
      audio_set_volume: ({ role, volume }) => {
        volumes = { ...volumes, [role as string]: volume as number };
        return volumes;
      },
    });
    await waitFor(() => expect(slider("Main")).toHaveValue("80"));
    expect(slider("Preview")).toHaveValue("35");
    expect(slider("Preview")).toHaveAttribute("aria-valuetext", "35%");

    await move("Main", 60);
    await move("Preview", 0);
    expect(sent(calls, "audio_set_volume")).toEqual([
      { role: "main", volume: 60 },
      { role: "preview", volume: 0 },
    ]);
    expect(slider("Main")).toHaveValue("60");
    expect(slider("Preview").parentElement).toHaveTextContent("🔇");
  });

  it("sends one change at a time, then only the newest, while the slider is dragged", async () => {
    const answers: (() => void)[] = [];
    let volumes = { main: 100, preview: 100 };
    const { calls } = await setup({
      audio_set_volume: ({ role, volume }) =>
        new Promise((resolve) =>
          answers.push(() => {
            volumes = { ...volumes, [role as string]: volume as number };
            resolve(volumes);
          }),
        ),
    });
    await waitFor(() => expect(slider("Main")).toBeEnabled());
    await move("Main", 90);
    await move("Main", 70);
    await move("Main", 50);
    expect(slider("Main")).toHaveValue("50");
    expect(sent(calls, "audio_set_volume")).toEqual([{ role: "main", volume: 90 }]);

    // Rust's answer to the first doesn't pull the slider back.
    await act(async () => answers[0]());
    expect(slider("Main")).toHaveValue("50");
    expect(sent(calls, "audio_set_volume")).toEqual([
      { role: "main", volume: 90 },
      { role: "main", volume: 50 },
    ]);
    await act(async () => answers[1]());
    expect(slider("Main")).toHaveValue("50");
  });

  it("says why a volume couldn't be set, and shows the one Rust has", async () => {
    await setup({
      audio_volumes: () => ({ main: 100, preview: 100 }),
      audio_set_volume: () => Promise.reject("the output is gone"),
    });
    await waitFor(() => expect(slider("Main")).toBeEnabled());
    await move("Main", 20);
    expect(await bar().findByRole("alert")).toHaveTextContent("the output is gone");
    expect(slider("Main")).toHaveValue("100");
  });

  it("keeps saying why when Rust can't even say what the volume is", async () => {
    let reads = 0;
    await setup({
      audio_volumes: () => {
        reads += 1;
        return reads === 1 ? { main: 100, preview: 100 } : Promise.reject("gone");
      },
      audio_set_volume: () => Promise.reject("the output is gone"),
    });
    await waitFor(() => expect(slider("Main")).toBeEnabled());
    await move("Main", 20);
    expect(await bar().findByRole("alert")).toHaveTextContent("the output is gone");
  });

  it("updates the store kept over a hot reload: new actions, new fields, fresh state", async () => {
    fakeBackend({ ...playerHandlers(), audio_volumes: () => ({ main: 30, preview: 60 }) });
    const old = async () => {};
    // A store from before volumes existed, with an older action.
    const before: Partial<PlayerState> = { ...usePlayerStore.getState(), setVolume: old };
    delete before.volumes;
    usePlayerStore.setState(before as PlayerState, true);
    usePlayerStore.setState({ error: "kept" });
    updateKeptStore(usePlayerStore);
    const state = usePlayerStore.getState();
    expect(state.setVolume).not.toBe(old);
    expect(state.error).toBe("kept");
    await waitFor(() =>
      expect(usePlayerStore.getState().volumes).toEqual({ main: 30, preview: 60 }),
    );
  });
});

describe("both outputs on one device", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    usePlayerStore.setState(initialPlayerState);
  });

  // Both on the system default, the MacBook's speakers: Rust says so.
  const shared: AudioDevicesView = {
    ...DEVICES,
    defaultName: "MacBook Speakers",
    shared: "MacBook Speakers",
    sameAsMain: [null, "coreaudio:speakers"],
  };
  const warning = () =>
    bar()
      .queryByText(
        "⚠️ Main and Preview both play on MacBook Speakers: the dancers will hear your previews.",
      )
      ?.closest("p") ?? null;
  const option = (picker: string, name: string) =>
    within(bar().getByLabelText(picker)).getByRole("option", { name });

  it("names the system default, and warns while they share it", async () => {
    await setup({ audio_devices: () => shared });
    expect(option("Main output", "System default (MacBook Speakers)")).toBeInTheDocument();
    expect(warning()).toHaveAttribute("role", "status");
    expect(bar().getByLabelText("Main output")).toHaveClass("shared");
    expect(bar().getByLabelText("Preview output")).toHaveClass("shared");
  });

  it("names, for each output on the system default, the device it plays on", async () => {
    // Windows: the preview opened on the speakers stays there when the
    // headphones become the default; the main, on the USB, would open there.
    await setup({
      audio_devices: () => ({
        ...DEVICES,
        main: "coreaudio:usb",
        mainOn: "USB Headphones",
        previewOn: "MacBook Speakers",
        defaultName: "Headphones",
      }),
    });
    expect(option("Preview output", "System default (MacBook Speakers)")).toBeInTheDocument();
    expect(option("Main output", "System default (Headphones)")).toBeInTheDocument();
  });

  it("grays out the main's device in the preview's list while the music plays", async () => {
    await setup({ audio_devices: () => shared, playback_view: () => playing() });
    expect(option("Preview output", "System default (MacBook Speakers)")).toBeDisabled();
    expect(option("Preview output", "MacBook Speakers")).toBeDisabled();
    expect(option("Preview output", "USB Headphones")).toBeEnabled();
    // Paused: any device again.
    act(() => usePlayerStore.setState({ playback: makePlayback({ state: "paused" }) }));
    expect(option("Preview output", "MacBook Speakers")).toBeEnabled();
  });

  it("asks before a preview the dancers would hear: Play previews, Cancel doesn't", async () => {
    let answer = "Cancel";
    const { user, calls } = await setup({
      playback_view: () => playing(),
      preview_play: (args) =>
        args.allowSameAsMain ? started(previewing(args.path as string)) : { kind: "sameAsMain" },
      "plugin:dialog|message": () => answer,
    });
    await user.click(screen.getByRole("button", { name: "Preview La yumba" }));
    await waitFor(() => expect(sent(calls, "plugin:dialog|message")).toHaveLength(1));
    expect(sent(calls, "plugin:dialog|message")[0]).toMatchObject({
      message: "Preview on same channel as main?",
      buttons: { OkCancelCustom: ["Play", "Cancel"] },
    });
    expect(sent(calls, "preview_play")).toEqual([
      { path: "/music/La yumba.mp3", allowSameAsMain: false },
    ]);
    expect(usePlayerStore.getState().preview).toBeNull();

    answer = "Play";
    await user.click(screen.getByRole("button", { name: "Preview La yumba" }));
    await waitFor(() => expect(sent(calls, "preview_play")).toHaveLength(3));
    expect(sent(calls, "preview_play")[2]).toEqual({
      path: "/music/La yumba.mp3",
      allowSameAsMain: true,
    });
    expect(usePlayerStore.getState().preview?.path).toBe("/music/La yumba.mp3");
  });

  it("closes the warning until a choice of the DJ's shares a device again", async () => {
    const { user } = await setup({
      audio_devices: () => shared,
      audio_set_device: () => shared,
    });
    await user.click(bar().getByRole("button", { name: "Close the warning" }));
    expect(warning()).toBeNull();
    // Rust telling the page of the devices again (macOS rerouting) isn't
    // the DJ's choice: it stays closed.
    await act(() => emit("audio-devices", shared));
    expect(warning()).toBeNull();
    // Choosing a device that shares: back.
    await user.selectOptions(bar().getByLabelText("Preview output"), "MacBook Speakers");
    expect(warning()).not.toBeNull();
  });

  it("shows a closed warning again when sharing begins anew, whatever its cause", async () => {
    const { user } = await setup({ audio_devices: () => shared });
    await user.click(bar().getByRole("button", { name: "Close the warning" }));
    expect(warning()).toBeNull();
    // No longer shared (another device), then shared again by itself (the
    // headphones' cable pulled, macOS moving the preview to the speakers).
    await act(() => emit("audio-devices", { ...shared, version: 2, shared: null, sameAsMain: [] }));
    await act(() => emit("audio-devices", { ...shared, version: 3 }));
    expect(warning()).not.toBeNull();
  });

  it("keeps a closed warning closed when a late answer says they didn't share", async () => {
    let answer: (devices: AudioDevicesView) => void = () => {};
    let first = true;
    const { user } = await setup({
      audio_devices: () => {
        if (first) {
          first = false;
          return { ...shared, version: 2 };
        }
        return new Promise((resolve) => (answer = resolve));
      },
    });
    await user.click(bar().getByRole("button", { name: "Close the warning" }));
    fireEvent.pointerEnter(bar().getByLabelText("Main output")); // A slow answer.
    // Older than what's shown (made before the sharing began): ignored.
    await act(async () => answer({ ...shared, version: 1, shared: null }));
    await act(() => emit("audio-devices", { ...shared, version: 3 }));
    expect(warning()).toBeNull();
  });

  it("opens the closed warning again when a preview on the main's device is tried", async () => {
    const { user } = await setup({
      audio_devices: () => shared,
      playback_view: () => playing(),
      // Rust asks, and tells the main window so.
      preview_play: () => {
        void emit("preview-asked", shared);
        return { kind: "sameAsMain" };
      },
      "plugin:dialog|message": () => "Cancel",
    });
    await user.click(bar().getByRole("button", { name: "Close the warning" }));
    expect(warning()).toBeNull();
    await user.click(screen.getByRole("button", { name: "Preview La yumba" }));
    await waitFor(() => expect(warning()).not.toBeNull());
  });

  it("asks before ▶ resumes a preview the dancers would hear", async () => {
    let answer = "Cancel";
    const { user, calls } = await setup({
      audio_devices: () => shared,
      playback_view: () => playing(),
      preview_view: () => previewing("/music/Recuerdo.mp3", { paused: true }),
      preview_resume: (args) => {
        if (args.allowSameAsMain) return started(previewing("/music/Recuerdo.mp3"));
        void emit("preview-asked", shared);
        return { kind: "sameAsMain" };
      },
      "plugin:dialog|message": () => answer,
    });
    await user.click(bar().getByRole("button", { name: "Close the warning" }));
    const strip = within(bar().getByRole("group", { name: "Preview" }));
    await user.click(strip.getByRole("button", { name: "Resume preview" }));
    // Asked, and the warning is back; Cancel leaves it paused.
    await waitFor(() => expect(warning()).not.toBeNull());
    expect(sent(calls, "plugin:dialog|message")[0]).toMatchObject({
      message: "Preview on same channel as main?",
    });
    expect(sent(calls, "preview_resume")).toEqual([{ allowSameAsMain: false }]);
    expect(strip.getByRole("button", { name: "Resume preview" })).toBeInTheDocument();

    answer = "Play";
    await user.click(strip.getByRole("button", { name: "Resume preview" }));
    expect(await strip.findByRole("button", { name: "Pause preview" })).toBeInTheDocument();
    expect(sent(calls, "preview_resume")).toEqual([
      { allowSameAsMain: false },
      { allowSameAsMain: false },
      { allowSameAsMain: true },
    ]);
  });
});
