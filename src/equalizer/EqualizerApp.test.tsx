import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { EqState } from "../ipc/bindings/EqState";
import { usePreferencesStore } from "../settings/preferencesStore";
import { fakeBackend } from "../test/milonga";
import { EqButton } from "./EqButton";
import { EqualizerApp } from "./EqualizerApp";
import { initialEqualizerState, useEqualizerStore } from "./equalizerStore";
import { FLAT, withLevel } from "./levels";
import { CLIP_HOLD_MS } from "./useClipping";

const raised: EqState = { on: true, levels: withLevel(FLAT, 5, 6) };

/** Rust's side: it keeps what's set (within range, as Rust would). */
function backend(start: EqState = raised) {
  let now = start;
  const calls = fakeBackend({
    preferences: () => usePreferencesStore.getState().preferences,
    equalizer_view: () => now,
    equalizer_set: (args) => {
      now = args.eq as EqState;
      return now;
    },
    equalizer_window_open: () => null,
  });
  const sent = () =>
    calls.filter((c) => c.cmd === "equalizer_set").map((c) => c.args.eq as EqState);
  return { calls, sent };
}

describe("an equalizer window", () => {
  beforeEach(() => useEqualizerStore.setState(initialEqualizerState));

  it("shows its output's equalizer, and sets a level from its slider", async () => {
    const { sent } = backend();
    render(<EqualizerApp role="main" />);
    expect(screen.getByRole("heading", { name: "Main equalizer" })).toBeInTheDocument();
    const band = await screen.findByRole("slider", { name: "1 kHz" });
    await waitFor(() => expect(band).toHaveValue("6"));
    expect(screen.getByRole("textbox", { name: "1 kHz (dB)" })).toHaveValue("+6");
    expect(screen.getByRole("switch", { name: "Equalizer" })).toBeChecked();

    fireEvent.change(screen.getByRole("slider", { name: "32 Hz" }), { target: { value: "-4.5" } });
    await waitFor(() => expect(sent()).toHaveLength(1));
    expect(sent()[0].levels.bands[0]).toBe(-4.5);
    expect(sent()[0].levels.bands[5]).toBe(6);
    expect(screen.getByRole("textbox", { name: "32 Hz (dB)" })).toHaveValue("−4.5");
  });

  it("takes a level typed in, and puts back one that isn't in the range", async () => {
    const user = userEvent.setup();
    const { sent } = backend();
    render(<EqualizerApp role="main" />);
    const box = await screen.findByRole("textbox", { name: "Pre-amp (dB)" });
    await waitFor(() => expect(box).toBeEnabled());

    await user.click(box);
    await user.keyboard("-3{Enter}");
    await waitFor(() => expect(sent()).toHaveLength(1));
    expect(sent()[0].levels.preamp).toBe(-3);
    expect(box).toHaveValue("−3");

    // Out of range: back to the last, nothing sent (leaving the box too).
    await user.clear(box);
    await user.type(box, "20");
    await user.tab();
    expect(box).toHaveValue("−3");
    expect(screen.getByRole("slider", { name: "Pre-amp" })).toHaveValue("-3");
    // Escape too.
    await user.click(box);
    await user.keyboard("7{Escape}");
    await user.tab();
    expect(box).toHaveValue("−3");
    expect(sent()).toHaveLength(1);
  });

  it("turns on and off, and Reset puts every level back to 0 (on or off)", async () => {
    const user = userEvent.setup();
    const { sent } = backend();
    render(<EqualizerApp role="main" />);
    const toggle = await screen.findByRole("switch", { name: "Equalizer" });
    await waitFor(() => expect(toggle).toBeChecked());
    await user.click(toggle);
    await waitFor(() => expect(sent()).toHaveLength(1));
    expect(sent()[0]).toEqual({ ...raised, on: false });
    expect(screen.getByText(/the music plays as recorded/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Reset" }));
    await waitFor(() => expect(sent()).toHaveLength(2));
    expect(sent()[1]).toEqual({ on: false, levels: FLAT });
  });

  it("is the preview's, told apart, and follows a change made in another window", async () => {
    backend({ on: false, levels: FLAT });
    const { container } = render(<EqualizerApp role="preview" />);
    expect(screen.getByRole("heading", { name: "Preview equalizer" })).toBeInTheDocument();
    expect(screen.getByText("The headphones")).toBeInTheDocument();
    expect(container.querySelector(".equalizer-preview")).not.toBeNull();
    const toggle = await screen.findByRole("switch", { name: "Equalizer" });
    await waitFor(() => expect(toggle).toBeEnabled());

    // The main's: not this one's.
    await act(() => emit("equalizer", { role: "main", state: raised }));
    expect(toggle).not.toBeChecked();
    await act(() => emit("equalizer", { role: "preview", state: raised }));
    expect(toggle).toBeChecked();
    expect(screen.getByRole("slider", { name: "1 kHz" })).toHaveValue("6");
  });
});

describe("an equalizer window's changes", () => {
  beforeEach(() => useEqualizerStore.setState(initialEqualizerState));

  it("are sent one at a time, only the newest waiting one, while the newest shows", async () => {
    const answers: (() => void)[] = [];
    const calls = fakeBackend({
      preferences: () => usePreferencesStore.getState().preferences,
      equalizer_view: () => raised,
      // Rust answers only when the test says.
      equalizer_set: (args) => new Promise((resolve) => answers.push(() => resolve(args.eq))),
    });
    const sent = () => calls.filter((c) => c.cmd === "equalizer_set");
    render(<EqualizerApp role="main" />);
    const band = await screen.findByRole("slider", { name: "64 Hz" });
    await waitFor(() => expect(band).toBeEnabled());

    for (const value of ["1", "2", "3"]) fireEvent.change(band, { target: { value } });
    expect(band).toHaveValue("3");
    await waitFor(() => expect(sent()).toHaveLength(1));
    await act(async () => answers.shift()?.());
    await waitFor(() => expect(sent()).toHaveLength(2));
    // The first, then the newest: 2 was never sent.
    expect(sent().map((c) => (c.args.eq as EqState).levels.bands[1])).toEqual([1, 3]);
    expect(band).toHaveValue("3");
    await act(async () => answers.shift()?.());
    expect(band).toHaveValue("3");
  });

  it("refused, say why and show what Rust has", async () => {
    fakeBackend({
      preferences: () => usePreferencesStore.getState().preferences,
      equalizer_view: () => raised,
      equalizer_set: () => Promise.reject("the app's state is damaged"),
    });
    render(<EqualizerApp role="main" />);
    const band = await screen.findByRole("slider", { name: "1 kHz" });
    await waitFor(() => expect(band).toHaveValue("6"));
    fireEvent.change(band, { target: { value: "-9" } });
    expect(await screen.findByRole("alert")).toHaveTextContent("damaged");
    await waitFor(() => expect(band).toHaveValue("6"));
  });

  it("include a slider double-clicked back to 0", async () => {
    const user = userEvent.setup();
    const { sent } = backend();
    render(<EqualizerApp role="main" />);
    const band = await screen.findByRole("slider", { name: "1 kHz" });
    await waitFor(() => expect(band).toHaveValue("6"));
    await user.dblClick(band);
    await waitFor(() => expect(sent()[sent().length - 1]?.levels.bands[5]).toBe(0));
  });
});

describe("the clip light", () => {
  beforeEach(() => useEqualizerStore.setState(initialEqualizerState));
  afterEach(() => vi.useRealTimers());

  it("lights while its output's sound clips, and a moment after, with the hint to lower the pre-amp", async () => {
    backend();
    const { container } = render(<EqualizerApp role="preview" />);
    await waitFor(() => expect(screen.getByRole("switch", { name: "Equalizer" })).toBeChecked());
    const lit = () => container.querySelector(".eq-clip.lit") !== null;
    const status = screen.getByRole("status");
    expect(lit()).toBe(false);
    expect(status).toHaveTextContent("Boosting? Lower the pre-amp to keep the sound clean.");

    vi.useFakeTimers();
    // The main's: not this one's.
    await act(() => emit("clipping", "main"));
    expect(lit()).toBe(false);
    await act(() => emit("clipping", "preview"));
    expect(lit()).toBe(true);
    expect(status).toHaveTextContent("Clipping: lower the pre-amp.");

    // Said again while lit: it stays lit, held from the last.
    act(() => vi.advanceTimersByTime(CLIP_HOLD_MS - 100));
    await act(() => emit("clipping", "preview"));
    act(() => vi.advanceTimersByTime(CLIP_HOLD_MS - 100));
    expect(lit()).toBe(true);
    act(() => vi.advanceTimersByTime(100));
    expect(lit()).toBe(false);
    expect(status).toHaveTextContent("Boosting?");
  });

  it("with the equalizer off, says the recording clips, and the volume is the cure", async () => {
    backend({ on: false, levels: FLAT });
    render(<EqualizerApp role="main" />);
    await waitFor(() => expect(screen.getByRole("switch", { name: "Equalizer" })).toBeEnabled());
    const status = screen.getByRole("status");
    expect(status).toHaveTextContent("Off: the music plays as recorded.");
    await act(() => emit("clipping", "main"));
    expect(status).toHaveTextContent("Clipping in the recording: lower the volume.");
  });
});

describe("the EQ button", () => {
  it("opens its output's equalizer, and shows whether it's on", async () => {
    const user = userEvent.setup();
    const { calls } = backend({ on: false, levels: FLAT });
    render(<EqButton role="preview" />);
    const button = screen.getByRole("button", { name: "Preview equalizer, off" });
    await waitFor(() => expect(calls.some((c) => c.cmd === "equalizer_view")).toBe(true));
    await user.click(button);
    expect(calls.find((c) => c.cmd === "equalizer_window_open")?.args).toEqual({
      role: "preview",
    });

    await act(() => emit("equalizer", { role: "preview", state: raised }));
    expect(screen.getByRole("button", { name: "Preview equalizer, on" })).toHaveClass("on");
    await act(() => emit("equalizer", { role: "main", state: { on: false, levels: FLAT } }));
    expect(screen.getByRole("button", { name: "Preview equalizer, on" })).toBeInTheDocument();
  });

  it("turns red while its output's sound clips", async () => {
    backend();
    render(<EqButton role="main" />);
    await waitFor(() => screen.getByRole("button", { name: "Main equalizer, on" }));
    await act(() => emit("clipping", "preview"));
    expect(screen.getByRole("button", { name: "Main equalizer, on" })).not.toHaveClass("clipping");
    await act(() => emit("clipping", "main"));
    expect(screen.getByRole("button", { name: "Main equalizer, on, clipping" })).toHaveClass(
      "clipping",
    );
  });
});
