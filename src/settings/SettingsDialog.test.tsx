import { emit } from "@tauri-apps/api/event";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { fakeBackend } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import {
  DEFAULT_PREFERENCES,
  initialPreferencesState,
  usePreferencesStore,
} from "./preferencesStore";
import { SettingsDialog } from "./SettingsDialog";

type Handlers = Parameters<typeof fakeBackend>[0];

async function setup(handlers: Handlers = {}) {
  const user = userEvent.setup();
  const calls = fakeBackend({ ...settingsHandlers(), ...handlers });
  render(
    <>
      <button type="button">Elsewhere</button>
      <SettingsDialog />
    </>,
  );
  await act(() => usePreferencesStore.getState().load());
  return { user, calls };
}

/** The DJ chooses Settings… in the app's menu. */
const openFromMenu = () => act(() => emit("open-settings"));
const dialog = () => screen.getByRole("dialog", { name: "Settings" });
const checkbox = () =>
  screen.getByRole("checkbox", { name: "Double-click a track or cortina to start playing" });

describe("the Settings window", () => {
  beforeEach(() => usePreferencesStore.setState(initialPreferencesState));

  it("opens from the menu, with double-click to play on", async () => {
    await setup();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    await openFromMenu();
    expect(dialog()).toBeInTheDocument();
    expect(checkbox()).toBeChecked();
    expect(screen.getByRole("button", { name: "Done" })).toHaveFocus();
  });

  it("saves a change at once, for the app", async () => {
    const { user, calls } = await setup();
    await openFromMenu();
    await user.click(checkbox());
    expect(checkbox()).not.toBeChecked();
    expect(calls.filter((c) => c.cmd === "preferences_set").map((c) => c.args)).toEqual([
      {
        preferences: { ...DEFAULT_PREFERENCES, doubleClickToPlay: false },
      },
    ]);
    expect(usePreferencesStore.getState().preferences.doubleClickToPlay).toBe(false);
  });

  it("chooses the appearance, System default to start with", async () => {
    const { user, calls } = await setup();
    await openFromMenu();
    const appearance = screen.getByLabelText("Appearance");
    expect(appearance).toHaveValue("system");
    await user.selectOptions(appearance, "Dark");
    expect(appearance).toHaveValue("dark");
    expect(calls.filter((c) => c.cmd === "preferences_set").map((c) => c.args)).toEqual([
      { preferences: expect.objectContaining({ appearance: "dark" }) },
    ]);
  });

  it("makes everything behind it inert while it's open", async () => {
    const { user } = await setup();
    const behind = screen.getByRole("button", { name: "Elsewhere" }).parentElement!;
    await openFromMenu();
    expect(behind).toHaveAttribute("inert");
    expect(dialog().closest("[inert]")).toBeNull();
    // Choosing Settings… again changes nothing.
    await openFromMenu();
    await user.click(screen.getByRole("button", { name: "Done" }));
    expect(behind).not.toHaveAttribute("inert");
  });

  it("keeps the last of two quick changes, in Rust and on screen", async () => {
    const answers: (() => void)[] = [];
    const kept: boolean[] = [];
    const { user, calls } = await setup({
      preferences_set: (args) =>
        new Promise((resolve) => {
          const wanted = args.preferences as { doubleClickToPlay: boolean };
          answers.push(() => {
            kept.push(wanted.doubleClickToPlay);
            resolve(wanted);
          });
        }),
    });
    await openFromMenu();
    await user.click(checkbox());
    await user.click(checkbox());
    expect(checkbox()).toBeChecked();
    // One at a time: the second waits for the first.
    expect(calls.filter((c) => c.cmd === "preferences_set")).toHaveLength(1);
    await act(async () => answers[0]());
    await act(async () => answers[1]());
    expect(kept).toEqual([false, true]);
    expect(checkbox()).toBeChecked();
  });

  it("shows the preference as Rust last kept it", async () => {
    await setup({
      ...settingsHandlers({
        ...DEFAULT_PREFERENCES,
        doubleClickToPlay: false,
        defaultFadeMs: 4500,
      }),
    });
    await openFromMenu();
    expect(checkbox()).not.toBeChecked();
    expect(screen.getByLabelText("Default cortina fade (seconds)")).toHaveValue(4.5);
  });

  it("sets the default cortina fade time, in seconds", async () => {
    const { user, calls } = await setup();
    await openFromMenu();
    const fade = () => screen.getByLabelText("Default cortina fade (seconds)");
    expect(fade()).toHaveValue(3);
    await user.clear(fade());
    await user.type(fade(), "4.5{Enter}");
    expect(calls.filter((c) => c.cmd === "preferences_set").map((c) => c.args)).toEqual([
      {
        preferences: { ...DEFAULT_PREFERENCES, defaultFadeMs: 4500 },
      },
    ]);
    await waitFor(() => expect(fade()).toHaveValue(4.5));

    // Escape closes the window, keeping what was typed, as Done does.
    await user.clear(fade());
    await user.type(fade(), "6{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    const saved = calls.filter((c) => c.cmd === "preferences_set");
    expect(saved[saved.length - 1].args).toEqual({
      preferences: { ...DEFAULT_PREFERENCES, defaultFadeMs: 6000 },
    });
    await openFromMenu();

    // Out of range: refused, and nothing is sent.
    await user.clear(fade());
    await user.type(fade(), "45");
    expect(screen.getByText("Enter 0.5 to 30 seconds.")).toBeInTheDocument();
    await user.tab();
    expect(calls.filter((c) => c.cmd === "preferences_set")).toHaveLength(2);
  });

  it("sets when cortinas fade by themselves, once turned on in a milonga", async () => {
    const { user, calls } = await setup();
    await openFromMenu();
    const at = () => screen.getByLabelText("Cortinas fade by themselves after (seconds)");
    expect(at()).toHaveValue(40);
    await user.clear(at());
    await user.type(at(), "55{Enter}");
    expect(calls.filter((c) => c.cmd === "preferences_set").map((c) => c.args)).toEqual([
      { preferences: { ...DEFAULT_PREFERENCES, defaultCortinaFadeAtMs: 55_000 } },
    ]);
    // Out of range: refused.
    await user.clear(at());
    await user.type(at(), "700");
    expect(screen.getByText("Enter 5 to 600 seconds.")).toBeInTheDocument();
  });

  it("sets the tracks per tanda a new milonga starts with", async () => {
    const { user, calls } = await setup();
    await openFromMenu();
    expect(
      screen.getByRole("heading", { name: "Default tanda size by genre" }),
    ).toBeInTheDocument();
    const sizes = within(screen.getByRole("group", { name: "Default tanda size by genre" }));
    await user.click(sizes.getByRole("button", { name: "Add a genre" }));
    await user.type(sizes.getByRole("textbox", { name: "New genre" }), "Tango{Enter}");
    expect(calls.filter((c) => c.cmd === "preferences_set").map((c) => c.args)).toEqual([
      {
        preferences: {
          ...DEFAULT_PREFERENCES,
          defaultTandaSizes: [{ genre: "Tango", tracks: 4 }],
        },
      },
    ]);
  });

  it("colors the library's genres, each name shown in its color, a color kept once it rests", async () => {
    const { user, calls } = await setup();
    await openFromMenu();
    const colors = within(screen.getByRole("group", { name: "Genre colors" }));
    await user.click(colors.getByRole("button", { name: "Add a genre" }));
    await user.type(colors.getByRole("textbox", { name: "New genre" }), "Vals{Enter}");
    const saved = () =>
      calls
        .filter((c) => c.cmd === "preferences_set")
        .map((c) => (c.args.preferences as { genreColors: unknown }).genreColors);
    expect(saved()).toEqual([[{ genre: "Vals", color: "#2e8b57" }]]);
    const name = colors.getByRole("textbox", { name: "Genre Vals" });
    expect(name).toHaveClass("genre-colored");
    // As each theme shows it (sea green: a little darker on white, lighter on the dark theme).
    expect(name.style.getPropertyValue("--genre-light")).toBe("#23824f");
    expect(name.style.getPropertyValue("--genre-dark")).toMatch(/^#[0-9a-f]{6}$/);

    // The picker moved twice in a moment: its last color kept, once.
    const picker = colors.getByLabelText("Color of Vals");
    fireEvent.change(picker, { target: { value: "#ffd700" } });
    fireEvent.change(picker, { target: { value: "#ff8c00" } });
    expect(saved()).toHaveLength(1);
    await waitFor(() => expect(saved()).toHaveLength(2));
    expect(saved()[1]).toEqual([{ genre: "Vals", color: "#ff8c00" }]);
    // Darker in the light theme, to be read on white.
    expect(name.style.getPropertyValue("--genre-light")).not.toBe("#ff8c00");
    expect(name.style.getPropertyValue("--genre-dark")).toBe("#ff8c00");
  });

  it("chooses the cortina folder in Rust's dialog, and removes it", async () => {
    let answer: () => string | null = () => "/Users/dj/Music/Cortinas";
    const { user, calls } = await setup({
      ...settingsHandlers(undefined, () => answer()),
    });
    await openFromMenu();
    const field = () => within(screen.getByRole("group", { name: "Cortina folder" }));
    expect(field().getByText("None")).toBeInTheDocument();

    await user.click(field().getByRole("button", { name: "Choose folder…" }));
    expect(await field().findByText("Cortinas")).toBeInTheDocument();
    expect(field().getByText("/Users/dj/Music/Cortinas")).toBeInTheDocument();
    // The page never opens a dialog itself (that would open the folder's files to it).
    expect(calls.filter((c) => c.cmd.startsWith("plugin:dialog"))).toEqual([]);

    // Cancelled: nothing changes.
    answer = () => null;
    await user.click(field().getByRole("button", { name: "Choose folder…" }));
    expect(await field().findByText("Cortinas")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Remove cortina folder" }));
    expect(field().getByText("None")).toBeInTheDocument();
    expect(
      calls
        .filter((c) => c.cmd === "preferences_set")
        .map((c) => (c.args.preferences as { cortinaFolder: string | null }).cortinaFolder),
    ).toEqual([null]);
  });

  it("says why the folder couldn't be chosen", async () => {
    const { user } = await setup({
      cortina_folder_choose: () => Promise.reject("no dialog"),
    });
    await openFromMenu();
    const field = within(screen.getByRole("group", { name: "Cortina folder" }));
    await user.click(field.getByRole("button", { name: "Choose folder…" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("no dialog");
  });

  it("chooses the equalizer preset folder in Rust's dialog, and goes back to the default", async () => {
    let answer: () => string | null = () => "/Users/dj/Music/EQ";
    const { user, calls } = await setup({
      ...settingsHandlers(undefined, () => answer()),
    });
    await openFromMenu();
    const field = () => within(screen.getByRole("group", { name: "Equalizer preset folder" }));
    expect(field().getByText("Equalizer (default)")).toBeInTheDocument();
    // Rust's own path for it (where Documents is on this computer).
    expect(
      await field().findByText("/Users/dj/Documents/DJ Milongón/Equalizer"),
    ).toBeInTheDocument();
    expect(
      field().queryByRole("button", { name: "Use the default equalizer preset folder" }),
    ).not.toBeInTheDocument();

    await user.click(field().getByRole("button", { name: "Choose folder…" }));
    expect(await field().findByText("EQ")).toBeInTheDocument();
    expect(field().getByText("/Users/dj/Music/EQ")).toBeInTheDocument();
    expect(calls.filter((c) => c.cmd === "preset_folder_choose")).toHaveLength(1);

    // Cancelled: nothing changes.
    answer = () => null;
    await user.click(field().getByRole("button", { name: "Choose folder…" }));
    expect(await field().findByText("EQ")).toBeInTheDocument();

    await user.click(
      field().getByRole("button", { name: "Use the default equalizer preset folder" }),
    );
    expect(field().getByText("Equalizer (default)")).toBeInTheDocument();
    expect(
      calls
        .filter((c) => c.cmd === "preferences_set")
        .map((c) => (c.args.preferences as { presetFolder: string | null }).presetFolder),
    ).toEqual([null]);
  });

  it("closes with Done, Escape or a click outside, giving the focus back", async () => {
    const { user } = await setup();
    screen.getByRole("button", { name: "Elsewhere" }).focus();
    await openFromMenu();
    await user.click(screen.getByRole("button", { name: "Done" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Elsewhere" })).toHaveFocus();

    await openFromMenu();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    await openFromMenu();
    await user.click(dialog());
    expect(dialog()).toBeInTheDocument();
    await user.click(dialog().parentElement!);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("says why a change couldn't be made, and keeps the setting as it was", async () => {
    const { user } = await setup({
      preferences_set: () => Promise.reject("settings are locked"),
    });
    await openFromMenu();
    await user.click(checkbox());
    expect(await screen.findByRole("alert")).toHaveTextContent("settings are locked");
    expect(checkbox()).toBeChecked();
  });

  it("says where the problem log is", async () => {
    await setup();
    await openFromMenu();
    const section = screen.getByRole("region", { name: "Problem log" });
    expect(await within(section).findByText("/logs/dj-milongon/problems.log")).toBeInTheDocument();
  });

  it("says when the app has no problem log", async () => {
    await setup({ problem_log: () => null });
    await openFromMenu();
    const section = screen.getByRole("region", { name: "Problem log" });
    expect(await within(section).findByText("Not available")).toBeInTheDocument();
  });

  it("says why the preferences couldn't be read", async () => {
    await setup({ preferences: () => Promise.reject("no settings") });
    await openFromMenu();
    expect(screen.getByRole("alert")).toHaveTextContent("no settings");
    expect(checkbox()).toBeChecked();
  });
});
