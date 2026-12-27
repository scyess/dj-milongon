import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SavedTandaView } from "../ipc/bindings/SavedTandaView";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { onPageDrag, type PageDragged } from "../shared/pageDrag";
import { libraryHandlers } from "../test/library";
import { createFakeDrop, fakeBackend } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { forgetFocusTold } from "./focus";
import { LibraryPanel } from "./LibraryPanel";
import { initialLibraryState, useLibraryStore, whenMilongaChanges } from "./libraryStore";
import { initialSavedTandasState, useSavedTandasStore } from "./savedTandasStore";
import { initialPlayerState, usePlayerStore } from "../player/playerStore";
import { started } from "../test/player";

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

/** A saved tanda's track, its file named after it. */
function savedTrack(title: string, missing = false) {
  return { title, path: `/music/${title}.mp3`, missing };
}

const PUGLIESE: SavedTandaView = {
  id: "s1",
  name: "Pugliese 44",
  orchestra: "Osvaldo Pugliese",
  genre: "Tango",
  tracks: [savedTrack("Recuerdo"), savedTrack("La yumba")],
  time: { ms: 702_000, unknown: 0 },
};
const DI_SARLI: SavedTandaView = {
  id: "s2",
  name: "Di Sarli valses",
  orchestra: null,
  genre: "Vals",
  tracks: [savedTrack("Bahía Blanca", true)],
  // Its track's length unknown (its file missing, say): "at least".
  time: { ms: 0, unknown: 1 },
};

function setup(handlers: Parameters<typeof fakeBackend>[0] = {}) {
  let saved = [PUGLIESE, DI_SARLI];
  const calls = fakeBackend({
    ...settingsHandlers(),
    ...libraryHandlers(),
    saved_tandas: () => saved,
    ...handlers,
  });
  render(<LibraryPanel id="library" />);
  return { calls, setSaved: (next: SavedTandaView[]) => (saved = next) };
}

const tandasTab = () => screen.getByRole("tab", { name: /^Tandas/ });
const list = () => screen.getByRole("list", { name: "Saved tandas" });

describe("the library's Tandas tab", () => {
  beforeEach(() => {
    useLibraryStore.setState(initialLibraryState);
    useSavedTandasStore.setState(initialSavedTandasState);
    usePlayerStore.setState(initialPlayerState);
    usePreferencesStore.setState(initialPreferencesState);
  });

  it("lists the saved tandas by name, orchestra and genre, each opened to show its tracks", async () => {
    const user = userEvent.setup();
    setup();
    await waitFor(() => expect(tandasTab()).toHaveTextContent("Tandas 2"));
    expect(screen.getByRole("tab", { name: /^Tracks/ })).toHaveAttribute("aria-selected", "true");
    await user.click(tandasTab());
    expect(tandasTab()).toHaveAttribute("aria-selected", "true");
    const pugliese = screen.getByRole("button", { name: /^Pugliese 44/ });
    expect(pugliese).toHaveTextContent("Osvaldo Pugliese · Tango · 11:42");
    const diSarli = screen.getByRole("button", { name: /^Di Sarli valses/ });
    expect(diSarli).toHaveTextContent(/Vals · 0:00\+$/);
    expect(diSarli.querySelector(".saved-tanda-details")).toHaveAttribute(
      "title",
      "Not counting 1 track of unknown length",
    );
    expect(pugliese).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByText("La yumba")).not.toBeInTheDocument();
    await user.click(pugliese);
    expect(pugliese).toHaveAttribute("aria-expanded", "true");
    expect(within(list()).getByText("La yumba")).toBeInTheDocument();
    await user.click(pugliese);
    expect(screen.queryByText("La yumba")).not.toBeInTheDocument();
  });

  it("previews an opened tanda's track on the headphones, not a missing one, without dragging", async () => {
    const user = userEvent.setup();
    const { calls } = setup({
      preview_play: (args) =>
        started({
          path: args.path as string,
          positionMs: 0,
          durationMs: 1000,
          paused: false,
          notice: null,
        }),
    });
    await waitFor(() => expect(tandasTab()).toHaveTextContent("Tandas 2"));
    await user.click(tandasTab());
    await user.click(screen.getByRole("button", { name: /^Pugliese 44/ }));
    await user.click(screen.getByRole("button", { name: "Preview La yumba" }));
    expect(calls.find((c) => c.cmd === "preview_play")?.args).toEqual({
      path: "/music/La yumba.mp3",
      allowSameAsMain: false,
    });
    // Previewing: 🟥 stops it. Its own press: no drag, the tanda still open.
    await user.click(await screen.findByRole("button", { name: "Stop preview of La yumba" }));
    expect(calls.some((c) => c.cmd === "preview_control")).toBe(true);
    expect(calls.some((c) => c.cmd === "saved_tanda_drag_file")).toBe(false);
    expect(screen.getByRole("button", { name: /^Pugliese 44/ })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
    // Its file missing: no preview, and tagged.
    await user.click(screen.getByRole("button", { name: /^Di Sarli valses/ }));
    expect(screen.getByRole("button", { name: "Preview Bahía Blanca" })).toBeDisabled();
    expect(within(list()).getByText("missing")).toBeInTheDocument();
  });

  it("moves between the tabs with the arrow keys, and gives ⌘Z to the milonga on the Tandas tab", async () => {
    const user = userEvent.setup();
    forgetFocusTold();
    const { calls } = setup();
    const tracksTab = await screen.findByRole("tab", { name: /^Tracks/ });
    expect(tracksTab).toHaveAttribute("tabindex", "0");
    expect(tandasTab()).toHaveAttribute("tabindex", "-1");
    // What Rust is told from here on (at startup, it's told "not in it").
    const before = calls.filter((c) => c.cmd === "library_focus").length;
    const told = () =>
      calls
        .filter((c) => c.cmd === "library_focus")
        .slice(before)
        .map((c) => c.args.focused);
    await user.click(tracksTab);
    await waitFor(() => expect(told()).toEqual([true]));
    await user.keyboard("{ArrowRight}");
    expect(tandasTab()).toHaveFocus();
    expect(tandasTab()).toHaveAttribute("aria-selected", "true");
    expect(list()).toBeInTheDocument();
    // Its undo is the library's tracks': not on this tab.
    await waitFor(() => expect(told()).toEqual([true, false]));
    await user.keyboard("{Home}");
    expect(tracksTab).toHaveFocus();
    await waitFor(() => expect(told()).toEqual([true, false, true]));
  });

  it("says how to save one while there are none", async () => {
    const user = userEvent.setup();
    setup({ saved_tandas: () => [] });
    await user.click(tandasTab());
    expect(await screen.findByText(/No saved tandas yet/)).toBeInTheDocument();
  });

  it("asks before removing one, then tells the milonga (its tandas linked to it)", async () => {
    const user = userEvent.setup();
    const milonga = vi.fn();
    whenMilongaChanges(milonga);
    let answer = "Cancel";
    const { calls, setSaved } = setup({
      "plugin:dialog|message": () => answer,
      saved_tanda_remove: () => ({}),
    });
    await user.click(tandasTab());
    await user.click(
      await screen.findByRole("button", { name: "Remove Pugliese 44 from the library" }),
    );
    await waitFor(() => expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(true));
    const question = calls.find((c) => c.cmd === "plugin:dialog|message");
    expect(question?.args.message).toBe("Remove Pugliese 44 from the library?");
    expect(calls.some((c) => c.cmd === "saved_tanda_remove")).toBe(false);

    answer = "Remove";
    await user.click(screen.getByRole("button", { name: "Remove Pugliese 44 from the library" }));
    await waitFor(() => expect(milonga).toHaveBeenCalledOnce());
    expect(calls.find((c) => c.cmd === "saved_tanda_remove")?.args).toEqual({ id: "s1" });
    // Rust says they changed: listed again.
    setSaved([DI_SARLI]);
    await act(() => emit("saved-tandas"));
    await waitFor(() => expect(tandasTab()).toHaveTextContent("Tandas 1"));
    expect(screen.queryByText("Pugliese 44")).not.toBeInTheDocument();
  });

  it("drags a saved tanda into the milonga, but not from its ×, and a drag opens nothing", async () => {
    const user = userEvent.setup();
    const dropped: PageDragged[] = [];
    const stop = onPageDrag({
      onOver: () => {},
      onLeave: () => {},
      onDrop: (d) => dropped.push(d),
    });
    setup();
    await user.click(tandasTab());
    const row = (await screen.findByText("Di Sarli valses")).closest(".saved-tanda-row")!;
    // Pressed on ×: no drag.
    const remove = within(row as HTMLElement).getByRole("button", { name: /Remove/ });
    fireEvent.pointerDown(remove, { button: 0, clientX: 10, clientY: 10 });
    fireEvent.pointerMove(window, { clientX: 200, clientY: 200, buttons: 1 });
    fireEvent.pointerUp(window, { clientX: 200, clientY: 200 });
    expect(dropped).toEqual([]);

    fireEvent.pointerDown(row.querySelector(".saved-tanda-name")!, {
      button: 0,
      clientX: 10,
      clientY: 10,
    });
    fireEvent.pointerMove(window, { clientX: 200, clientY: 200, buttons: 1 });
    expect(document.querySelector(".library-drag-preview")).toHaveTextContent("Di Sarli valses");
    fireEvent.pointerUp(window, { clientX: 200, clientY: 200 });
    expect(dropped).toEqual([{ kind: "savedTanda", id: "s2" }]);
    // The click its end makes doesn't open it.
    fireEvent.click(row.querySelector(".saved-tanda-open")!);
    expect(row.querySelector(".saved-tanda-open")).toHaveAttribute("aria-expanded", "false");
    stop();
  });
});

afterEach(() => vi.restoreAllMocks());
