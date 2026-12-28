import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { EqState } from "../ipc/bindings/EqState";
import type { Preset } from "../ipc/bindings/Preset";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { fakeBackend } from "../test/milonga";
import { EqButton } from "./EqButton";
import { EqualizerApp } from "./EqualizerApp";
import { initialEqualizerState, useEqualizerStore } from "./equalizerStore";
import { FLAT, withLevel } from "./levels";
import { CLIP_HOLD_MS } from "./useClipping";

const raised: EqState = { on: true, levels: withLevel(FLAT, 5, 6) };

/** Rust's side: it keeps what's set (within range, as Rust would). */
function backend(start: EqState = raised, presets: Preset[] = []) {
  let now = start;
  let kept = presets;
  const calls = fakeBackend({
    preferences: () => usePreferencesStore.getState().preferences,
    equalizer_presets: () => kept,
    // Saved as "Saved" (the DJ's name in the dialog, as Rust would list it).
    equalizer_preset_save: () => {
      kept = [...kept, { name: "Saved", levels: { ...now.levels, balance: 0, mono: false } }];
      return { name: "Saved", presets: kept };
    },
    equalizer_view: () => now,
    equalizer_set: (args) => {
      now = args.eq as EqState;
      return now;
    },
    equalizer_window_open: () => null,
    equalizer_use_on_main: () => ({ on: false, levels: now.levels }),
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
    // Its scale says the unit.
    expect(screen.getByText("+15 dB")).toBeInTheDocument();
    expect(screen.getByText("−15 dB")).toBeInTheDocument();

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

describe("an equalizer window's balance and mono", () => {
  beforeEach(() => useEqualizerStore.setState(initialEqualizerState));

  it("are set, double-clicked back to the center, and put back by Reset", async () => {
    const user = userEvent.setup();
    const { sent } = backend();
    render(<EqualizerApp role="main" />);
    const balance = await screen.findByRole("slider", { name: "Balance" });
    await waitFor(() => expect(balance).toBeEnabled());
    expect(balance).toHaveAttribute("aria-valuetext", "Center");

    fireEvent.change(balance, { target: { value: "30" } });
    await waitFor(() => expect(sent()).toHaveLength(1));
    expect(sent()[0].levels.balance).toBe(30);
    expect(balance).toHaveAttribute("aria-valuetext", "Right 30");
    expect(screen.getByText("Right 30")).toBeInTheDocument();

    const mono = screen.getByRole("switch", { name: "Mono" });
    expect(mono).not.toBeChecked();
    await user.click(mono);
    await waitFor(() => expect(sent()).toHaveLength(2));
    expect(sent()[1].levels).toMatchObject({ balance: 30, mono: true, bands: raised.levels.bands });
    expect(mono).toBeChecked();

    await user.dblClick(balance);
    await waitFor(() => expect(sent()[sent().length - 1]?.levels.balance).toBe(0));
    fireEvent.change(balance, { target: { value: "-45" } });
    await waitFor(() => expect(sent()[sent().length - 1]?.levels.balance).toBe(-45));
    expect(balance).toHaveAttribute("aria-valuetext", "Left 45");
    // Its text centers it too (the keyboard's way back).
    const center = screen.getByRole("button", { name: "Center the balance" });
    await user.click(center);
    await waitFor(() => expect(sent()[sent().length - 1]?.levels.balance).toBe(0));
    expect(center).toHaveTextContent("Center");
    expect(center).toBeDisabled();
    fireEvent.change(balance, { target: { value: "-45" } });

    // Reset: every level to 0, centered, not mono (on stays on).
    await user.click(screen.getByRole("button", { name: "Reset" }));
    await waitFor(() => expect(sent()[sent().length - 1]).toEqual({ on: true, levels: FLAT }));
    expect(mono).not.toBeChecked();
  });

  it("are the main's too from the preview's window, by Use settings on Main", async () => {
    const user = userEvent.setup();
    const { calls } = backend();
    render(<EqualizerApp role="preview" />);
    const use = await screen.findByRole("button", { name: "Use settings on Main" });
    await waitFor(() => expect(use).toBeEnabled());
    await user.click(use);
    // The main's is off (the fake's): not heard yet, and it says so.
    await waitFor(() =>
      expect(screen.getByText("Main equalizer set (it's off).")).toBeInTheDocument(),
    );
    expect(calls.filter((c) => c.cmd === "equalizer_use_on_main")).toHaveLength(1);
  });

  it("say so a moment after each copy to the main", async () => {
    fakeBackend({
      preferences: () => usePreferencesStore.getState().preferences,
      equalizer_presets: () => [],
      equalizer_view: () => raised,
      equalizer_use_on_main: () => raised,
    });
    render(<EqualizerApp role="preview" />);
    const use = await screen.findByRole("button", { name: "Use settings on Main" });
    await waitFor(() => expect(use).toBeEnabled());
    vi.useFakeTimers();
    try {
      await act(async () => fireEvent.click(use));
      expect(screen.getByText("Main equalizer set.")).toBeInTheDocument();
      act(() => vi.advanceTimersByTime(2500));
      await act(async () => fireEvent.click(use));
      act(() => vi.advanceTimersByTime(2500));
      expect(screen.getByText("Main equalizer set.")).toBeInTheDocument();
      act(() => vi.advanceTimersByTime(500));
      expect(screen.queryByText("Main equalizer set.")).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it("go to the main by a button only the preview's window has", async () => {
    backend();
    render(<EqualizerApp role="main" />);
    await screen.findByRole("slider", { name: "Balance" });
    expect(screen.queryByRole("button", { name: "Use settings on Main" })).toBeNull();
  });

  it("go to the main once the DJ's last change has reached Rust", async () => {
    const user = userEvent.setup();
    const answers: (() => void)[] = [];
    const calls = fakeBackend({
      preferences: () => usePreferencesStore.getState().preferences,
      equalizer_presets: () => [],
      equalizer_view: () => raised,
      equalizer_set: (args) => new Promise((resolve) => answers.push(() => resolve(args.eq))),
      equalizer_use_on_main: () => raised,
    });
    render(<EqualizerApp role="preview" />);
    const balance = await screen.findByRole("slider", { name: "Balance" });
    await waitFor(() => expect(balance).toBeEnabled());
    fireEvent.change(balance, { target: { value: "10" } });
    await user.click(screen.getByRole("button", { name: "Use settings on Main" }));
    const order = () => calls.map((c) => c.cmd).filter((cmd) => cmd.startsWith("equalizer_"));
    expect(order()).not.toContain("equalizer_use_on_main");
    await act(async () => answers.shift()?.());
    await waitFor(() => expect(order()).toContain("equalizer_use_on_main"));
    expect(order().indexOf("equalizer_set")).toBeLessThan(order().indexOf("equalizer_use_on_main"));
  });

  it("refused to go to the main, say why", async () => {
    const user = userEvent.setup();
    fakeBackend({
      preferences: () => usePreferencesStore.getState().preferences,
      equalizer_presets: () => [],
      equalizer_view: () => raised,
      equalizer_use_on_main: () => Promise.reject("the app's state is damaged"),
    });
    render(<EqualizerApp role="preview" />);
    const use = await screen.findByRole("button", { name: "Use settings on Main" });
    await waitFor(() => expect(use).toBeEnabled());
    await user.click(use);
    expect(await screen.findByRole("alert")).toHaveTextContent("damaged");
    expect(screen.queryByText(/Main equalizer set/)).toBeNull();
  });
});

describe("an equalizer window's presets", () => {
  beforeEach(() => {
    useEqualizerStore.setState(initialEqualizerState);
    usePreferencesStore.setState(initialPreferencesState);
  });

  const warm: Preset = {
    name: "Warm",
    levels: { ...withLevel(withLevel(FLAT, null, -3), 0, 4), balance: 0, mono: false },
  };

  it("are listed after Manual, and one chosen sets the pre-amp and bands, not the balance or mono", async () => {
    const user = userEvent.setup();
    const start: EqState = { on: true, levels: { ...FLAT, balance: -20, mono: true } };
    const { sent } = backend(start, [warm]);
    render(<EqualizerApp role="main" />);
    const list = await screen.findByRole("combobox", { name: "Preset" });
    await waitFor(() => expect(screen.getByRole("option", { name: "Warm" })).toBeInTheDocument());
    expect(list).toHaveValue("");
    expect(screen.getByRole("option", { name: "Manual" })).toBeInTheDocument();

    await user.selectOptions(list, "Warm");
    await waitFor(() => expect(sent()).toHaveLength(1));
    expect(sent()[0].levels).toEqual({ ...warm.levels, balance: -20, mono: true });
    expect(list).toHaveValue("Warm");
    expect(screen.getByRole("slider", { name: "Pre-amp" })).toHaveValue("-3");

    // A slider moved: Manual (the owner's).
    fireEvent.change(screen.getByRole("slider", { name: "64 Hz" }), { target: { value: "2" } });
    expect(list).toHaveValue("");
  });

  it("are read again as the list is reached, and Save Preset adds this one", async () => {
    const user = userEvent.setup();
    const { calls } = backend(raised, []);
    render(<EqualizerApp role="preview" />);
    const list = await screen.findByRole("combobox", { name: "Preset" });
    await waitFor(() => expect(list).toBeEnabled());
    const reads = () => calls.filter((c) => c.cmd === "equalizer_presets").length;
    const before = reads();
    fireEvent.pointerEnter(list);
    await waitFor(() => expect(reads()).toBe(before + 1));

    await user.click(screen.getByRole("button", { name: "Save Preset…" }));
    expect(calls.find((c) => c.cmd === "equalizer_preset_save")?.args).toEqual({ role: "preview" });
    // Listed, and shown: the levels are the new preset's.
    await waitFor(() => expect(list).toHaveValue("Saved"));
  });

  it("alike are each their own: the one chosen or saved shows", async () => {
    const user = userEvent.setup();
    // "A warm" comes first by name, with Warm's levels.
    const { calls } = backend(raised, [{ ...warm, name: "A warm" }, warm]);
    render(<EqualizerApp role="main" />);
    const list = await screen.findByRole("combobox", { name: "Preset" });
    await waitFor(() => expect(screen.getByRole("option", { name: "Warm" })).toBeInTheDocument());

    await user.selectOptions(list, "Warm");
    await waitFor(() => expect(calls.some((c) => c.cmd === "equalizer_set")).toBe(true));
    expect(list).toHaveValue("Warm");
    await user.selectOptions(list, "A warm");
    expect(list).toHaveValue("A warm");

    // Saved as another, alike: that one.
    await user.click(screen.getByRole("button", { name: "Save Preset…" }));
    await waitFor(() => expect(list).toHaveValue("Saved"));
  });

  it("are read again from another folder chosen in Settings", async () => {
    const { calls } = backend(raised, []);
    render(<EqualizerApp role="main" />);
    const list = await screen.findByRole("combobox", { name: "Preset" });
    await waitFor(() => expect(list).toBeEnabled());
    const reads = () => calls.filter((c) => c.cmd === "equalizer_presets").length;
    const before = reads();
    const preferences = usePreferencesStore.getState().preferences;
    // Another preference: not read again.
    await act(() => emit("preferences", { ...preferences, appearance: "dark" }));
    expect(reads()).toBe(before);
    await act(() => emit("preferences", { ...preferences, presetFolder: "/Users/dj/EQ" }));
    await waitFor(() => expect(reads()).toBe(before + 1));
  });

  it("that can't be read are none to choose from, until read again", async () => {
    let read: () => Preset[] | Promise<never> = () => [warm];
    fakeBackend({
      preferences: () => usePreferencesStore.getState().preferences,
      equalizer_view: () => raised,
      equalizer_presets: () => read(),
    });
    render(<EqualizerApp role="main" />);
    const list = await screen.findByRole("combobox", { name: "Preset" });
    await waitFor(() => expect(screen.getByRole("option", { name: "Warm" })).toBeInTheDocument());

    // Another folder, on a drive unplugged: not the last folder's.
    read = () => Promise.reject("the presets' folder couldn't be read: not there");
    fireEvent.focus(list);
    expect(await screen.findByRole("alert")).toHaveTextContent("not there");
    expect(screen.queryByRole("option", { name: "Warm" })).not.toBeInTheDocument();

    // Plugged in again.
    read = () => [warm];
    fireEvent.pointerEnter(list);
    await waitFor(() => expect(screen.getByRole("option", { name: "Warm" })).toBeInTheDocument());
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("that can't be read say why", async () => {
    fakeBackend({
      preferences: () => usePreferencesStore.getState().preferences,
      equalizer_view: () => raised,
      equalizer_presets: () => Promise.reject("the presets' folder couldn't be read: denied"),
    });
    render(<EqualizerApp role="main" />);
    expect(await screen.findByRole("alert")).toHaveTextContent("denied");
  });
});

describe("an equalizer window's changes", () => {
  beforeEach(() => useEqualizerStore.setState(initialEqualizerState));

  it("are sent one at a time, only the newest waiting one, while the newest shows", async () => {
    const answers: (() => void)[] = [];
    const calls = fakeBackend({
      preferences: () => usePreferencesStore.getState().preferences,
      equalizer_presets: () => [],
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
      equalizer_presets: () => [],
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
