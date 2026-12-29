import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LibrarySent } from "../ipc/bindings/LibrarySent";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { libraryHandlers, makeLibraryTrack } from "../test/library";
import { createFakeDrop, fakeBackend, makeView } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { LibraryPanel } from "./LibraryPanel";
import { initialLibraryState, useLibraryStore, whenMilongaChanges } from "./libraryStore";

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

// The system's menus need a real window: the test stands in for them.
const menus = vi.hoisted(() => ({
  shown: [] as { choices: readonly (string | null)[]; choose: (index: number) => void }[],
}));
vi.mock("../ipc/contextMenu", () => ({
  showTrackMenu: async () => {},
  showChoiceMenu: async (choices: readonly (string | null)[], choose: (index: number) => void) => {
    menus.shown.push({ choices, choose });
  },
}));

const TRACKS = [
  makeLibraryTrack({ title: "Recuerdo" }),
  makeLibraryTrack({ title: "La yumba" }),
  makeLibraryTrack({ title: "Gone", missing: true }),
  makeLibraryTrack({ title: "Mandria" }),
];

/** Rust's answer: added, `added` of them (`unused` left out of a cortina slot). */
const added = (count: number, unused = 0): LibrarySent => ({
  kind: "added",
  result: { view: makeView(), added: count, skipped: 0, unused },
});

async function setup(send: (args: Record<string, unknown>) => LibrarySent | Promise<never>) {
  const user = userEvent.setup();
  const calls = fakeBackend({
    ...settingsHandlers(),
    ...libraryHandlers(TRACKS),
    library_milonga_files: () => ["/music/La yumba.mp3"],
    library_send: send,
  });
  render(<LibraryPanel id="library" />);
  await usePreferencesStore.getState().load();
  await screen.findByText("Recuerdo");
  return { user, calls };
}

const grid = () => screen.getByRole("grid", { name: "Tracks" });
const send = (title: string) =>
  within(grid()).getByRole("button", { name: `Put “${title}” into the milonga` });
const sent = (calls: Awaited<ReturnType<typeof setup>>["calls"]) =>
  calls.filter((c) => c.cmd === "library_send").map((c) => c.args);
const notice = () => document.querySelector(".library-notice")!;

describe("➡ into the milonga", () => {
  beforeEach(() => {
    useLibraryStore.setState(initialLibraryState);
    usePreferencesStore.setState(initialPreferencesState);
    menus.shown = [];
  });

  it("puts its track where the milonga's selection says, the milonga told", async () => {
    const changed = vi.fn();
    whenMilongaChanges(changed);
    const { user, calls } = await setup(() => added(1));
    await user.click(send("Recuerdo"));
    await waitFor(() => expect(changed).toHaveBeenCalled());
    expect(sent(calls)).toEqual([{ paths: ["/music/Recuerdo.mp3"], target: null }]);
    expect(notice()).toHaveTextContent("Added “Recuerdo” to the milonga.");
    // Not a click on its row: nothing selected.
    expect(useLibraryStore.getState().selected).toEqual([]);
  });

  it("puts the selected tracks in with it, in the list's order, never a missing one", async () => {
    const { user, calls } = await setup(() => added(2, 1));
    await user.click(within(grid()).getByText("Mandria"));
    await user.keyboard("{Shift>}");
    await user.click(within(grid()).getByText("Recuerdo"));
    await user.keyboard("{/Shift}");
    await user.click(send("La yumba"));
    await waitFor(() => expect(sent(calls)).toHaveLength(1));
    expect(sent(calls)[0].paths).toEqual([
      "/music/Recuerdo.mp3",
      "/music/La yumba.mp3",
      "/music/Mandria.mp3",
    ]);
    // Into a cortina slot: one goes in.
    expect(notice()).toHaveTextContent(
      "Added 2 tracks to the milonga. 1 wasn't used: a cortina slot takes one.",
    );
    // A track outside the selection (La yumba alone now): only itself.
    await user.click(within(grid()).getByText("La yumba"));
    await user.click(send("Mandria"));
    await waitFor(() => expect(sent(calls)).toHaveLength(2));
    expect(sent(calls)[1].paths).toEqual(["/music/Mandria.mp3"]);
  });

  it("sends once for a double-click (as the other cells take one)", async () => {
    let answer: (sent: LibrarySent) => void = () => {};
    const { user, calls } = await setup(
      () => new Promise<LibrarySent>((resolve) => (answer = resolve)) as Promise<never>,
    );
    await user.dblClick(send("Recuerdo"));
    await waitFor(() => expect(sent(calls)).toHaveLength(1));
    act(() => answer(added(1)));
    await waitFor(() => expect(notice()).toHaveTextContent("Added “Recuerdo”"));
    expect(sent(calls)).toHaveLength(1);
  });

  it("says so when nothing went in (its file gone since)", async () => {
    const { user } = await setup(() => added(0));
    await user.click(send("Recuerdo"));
    await waitFor(() =>
      expect(notice()).toHaveTextContent(
        "Nothing was added to the milonga: its files couldn't be read.",
      ),
    );
  });

  it("offers the tandas and New Tanda when nothing is selected there", async () => {
    let answer: LibrarySent = {
      kind: "choose",
      tandas: [
        { label: "Tanda 1", info: "Osvaldo Pugliese 1944" },
        { label: "Pugliese 46", info: "" },
      ],
    };
    const { user, calls } = await setup(() => answer);
    await user.click(send("Recuerdo"));
    await waitFor(() => expect(menus.shown).toHaveLength(1));
    expect(menus.shown[0].choices).toEqual([
      "Tanda 1 · Osvaldo Pugliese 1944",
      "Pugliese 46",
      null,
      "New Tanda",
    ]);
    answer = added(1);
    act(() => menus.shown[0].choose(1));
    await waitFor(() => expect(sent(calls)).toHaveLength(2));
    expect(sent(calls)[1].target).toEqual({ kind: "tanda", index: 1 });
    act(() => menus.shown[0].choose(3));
    await waitFor(() => expect(sent(calls)).toHaveLength(3));
    expect(sent(calls)[2].target).toEqual({ kind: "newTanda" });
  });

  it("is faint for a track the milonga has, still working; off for a missing one", async () => {
    const { user, calls } = await setup(() => added(1));
    expect(send("La yumba")).toHaveClass("used");
    expect(send("Recuerdo")).not.toHaveClass("used");
    expect(send("Gone")).toBeDisabled();
    await user.click(send("La yumba"));
    await waitFor(() => expect(sent(calls)).toHaveLength(1));
  });

  it("sends the selected tracks with ⌘↵ (Ctrl+Enter here)", async () => {
    const { user, calls } = await setup(() => added(1));
    await user.click(within(grid()).getByText("Mandria"));
    fireEvent.keyDown(grid(), { key: "Enter", ctrlKey: true });
    await waitFor(() => expect(sent(calls)).toHaveLength(1));
    expect(sent(calls)[0].paths).toEqual(["/music/Mandria.mp3"]);
  });

  it("says why it couldn't", async () => {
    const { user } = await setup(() => Promise.reject("the milonga is busy"));
    await user.click(send("Recuerdo"));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Couldn't add to the milonga: the milonga is busy",
    );
  });
});
