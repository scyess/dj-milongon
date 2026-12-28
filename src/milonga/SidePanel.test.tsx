import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import { createFakeDrop, fakeBackend, makeTanda, makeTrackView, makeView } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { initialCortinaFolderState, useCortinaFolderStore } from "./cortinaFolderStore";
import { MilongaPane } from "./MilongaPane";
import { initialMilongaState, useMilongaStore } from "./milongaStore";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

/** Two tandas, a filled cortina slot between them, and a third tanda after an empty one. */
function milonga(): MilongaView {
  return makeView({
    tandas: [makeTanda(["Recuerdo", "La yumba"]), makeTanda(["Bahía Blanca"]), makeTanda(["Uno"])],
    cortinas: [makeTrackView({ title: "Fly me to the moon" }), null],
  });
}

async function setup(view = milonga()) {
  const user = userEvent.setup();
  fakeBackend({ milonga_view: () => view, milonga_edit: () => view });
  // App puts the display's section below the details: a stand-in here.
  render(<MilongaPane belowDetails={<p>The display's section</p>} />);
  await screen.findByRole("region", { name: "Tanda 1" });
  return user;
}

const panel = () => within(screen.getByRole("complementary", { name: "Details" }));
const tabs = () => panel().getAllByRole("tab");
const tab = (name: string) => panel().getByRole("tab", { name });
const names = () => tabs().map((t) => t.textContent);
const open = () => tabs().find((t) => t.getAttribute("aria-selected") === "true")?.textContent;

describe("the side panel's tabs", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    useCortinaFolderStore.setState(initialCortinaFolderState);
    usePreferencesStore.setState(initialPreferencesState);
  });

  it("has the milonga's tab alone with nothing selected, with the display's section", async () => {
    await setup();
    expect(names()).toEqual(["Milonga"]);
    expect(open()).toBe("Milonga");
    expect(panel().getByRole("region", { name: "Milonga settings" })).toBeInTheDocument();
    expect(panel().getByText("The display's section")).toBeInTheDocument();
  });

  it("opens a selected track's tab, beside its tanda's and the milonga's", async () => {
    const user = await setup();
    await user.click(screen.getByText("La yumba"));
    expect(names()).toEqual(["Milonga", "Tanda 1", "La yumba"]);
    expect(open()).toBe("La yumba");
    expect(panel().getByRole("button", { name: "Remove track" })).toBeInTheDocument();
    // The display's section only on the milonga's tab.
    expect(panel().queryByText("The display's section")).not.toBeInTheDocument();

    // The milonga's tab: its settings and the display; the track stays selected.
    await user.click(tab("Milonga"));
    expect(panel().getByRole("region", { name: "Milonga settings" })).toBeInTheDocument();
    expect(panel().getByText("The display's section")).toBeInTheDocument();
    const row = within(screen.getByRole("region", { name: "Tanda 1" })).getByText("La yumba");
    expect(row.closest("tr")).toHaveAttribute("aria-selected", "true");

    // The tanda's tab.
    await user.click(tab("Tanda 1"));
    expect(panel().getByRole("button", { name: "Remove tanda" })).toBeInTheDocument();
    expect(names()).toEqual(["Milonga", "Tanda 1", "La yumba"]);
  });

  it("opens a selected tanda's tab, beside the milonga's", async () => {
    const user = await setup();
    await user.click(screen.getByRole("heading", { name: "Tanda 2" }));
    expect(names()).toEqual(["Milonga", "Tanda 2"]);
    expect(open()).toBe("Tanda 2");
  });

  it("names a cortina's tab after its cortina, or its slot when empty", async () => {
    const user = await setup();
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    expect(names()).toEqual(["Milonga", "Fly me to the moon"]);
    expect(open()).toBe("Fly me to the moon");
    await user.click(screen.getByRole("group", { name: "Cortina 2" }));
    expect(names()).toEqual(["Milonga", "Cortina 2"]);
    // An empty slot: nothing to empty, so no ❌.
    expect(panel().queryByRole("button", { name: "Empty this slot" })).not.toBeInTheDocument();
  });

  it("shows a cortina's file name, and its whole path at a click on ▸", async () => {
    const path = "/Music/Cortinas/Fly me to the moon.mp3";
    const view = milonga();
    view.cortinas[0] = makeTrackView({ title: "Fly me to the moon", path });
    const user = await setup(view);
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    const text = panel().getByText("Fly me to the moon.mp3");
    expect(text).toHaveAttribute("title", path);
    const toggle = panel().getByRole("button", { name: "Whole path" });
    expect(toggle).toHaveAttribute("aria-pressed", "false");
    expect(toggle).toHaveAttribute("aria-controls", text.id);
    await user.click(toggle);
    expect(text).toHaveTextContent(path);
    expect(text).not.toHaveAttribute("title");
    expect(toggle).toHaveAttribute("aria-pressed", "true");
    await user.click(toggle);
    expect(text).toHaveTextContent(/^Fly me to the moon\.mp3$/);
  });

  it("keeps showing whole paths from one cortina to the next", async () => {
    const view = milonga();
    view.cortinas[1] = makeTrackView({ title: "Tea for two" });
    const user = await setup(view);
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    await user.click(panel().getByRole("button", { name: "Whole path" }));
    await user.click(screen.getByRole("group", { name: "Cortina 2" }));
    expect(panel().getByText("/music/Tea for two.mp3")).toBeInTheDocument();
    expect(panel().getByRole("button", { name: "Whole path" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
  });

  it("shows a track's file name once, under its fields, and its whole path at a click on ▸", async () => {
    const user = await setup();
    await user.click(screen.getByText("Recuerdo"));
    // Not in the subtitle any more, which has its whole text as a tooltip.
    expect(panel().getAllByText(/Recuerdo\.mp3/)).toHaveLength(1);
    expect(panel().getByText("Tanda 1, track 1")).toHaveAttribute("title", "Tanda 1, track 1");
    const text = panel().getByText("Recuerdo.mp3");
    expect(text).toHaveAttribute("title", "/music/Recuerdo.mp3");
    await user.click(panel().getByRole("button", { name: "Whole path" }));
    expect(text).toHaveTextContent("/music/Recuerdo.mp3");
    expect(text).not.toHaveAttribute("title");
    await user.click(panel().getByRole("button", { name: "Whole path" }));
    expect(text).toHaveTextContent(/^Recuerdo\.mp3$/);
  });

  it("offers Track Metadata on a track's tab and a cortina's", async () => {
    const user = await setup();
    await user.click(screen.getByText("Recuerdo"));
    expect(panel().getByRole("button", { name: "Track Metadata" })).toBeEnabled();
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    expect(panel().getByRole("button", { name: "Track Metadata" })).toBeEnabled();
  });

  it("gives a long title's tab the whole title as a tooltip", async () => {
    const long = "A title far too long to fit in a tab beside the others";
    const view = milonga();
    view.tandas[0].tracks[0] = makeTrackView({ title: long });
    const user = await setup(view);
    await user.click(screen.getByText(long));
    expect(tab(long)).toHaveAttribute("title", long);
  });

  it("stays on the tab the DJ chose while they edit, and opens the next item's", async () => {
    const user = await setup();
    await user.click(screen.getByText("La yumba"));
    await user.click(tab("Milonga"));
    const fade = panel().getByLabelText("Cortina fade (seconds)");
    await user.clear(fade);
    await user.type(fade, "5{Enter}");
    expect(open()).toBe("Milonga");
    // Another item selected: its own tab opens.
    await user.click(screen.getByText("Recuerdo"));
    expect(open()).toBe("Recuerdo");
  });

  it("moves between the tabs with the arrow keys, Home and End", async () => {
    const user = await setup();
    await user.click(screen.getByText("La yumba"));
    tab("La yumba").focus();
    await user.keyboard("{ArrowLeft}");
    expect(open()).toBe("Tanda 1");
    expect(tab("Tanda 1")).toHaveFocus();
    await user.keyboard("{Home}");
    expect(open()).toBe("Milonga");
    await user.keyboard("{End}");
    expect(open()).toBe("La yumba");
    // Both ways round.
    await user.keyboard("{ArrowRight}");
    expect(open()).toBe("Milonga");
    await user.keyboard("{ArrowLeft}");
    expect(open()).toBe("La yumba");
    // Only the open tab is in the Tab key's order; the panel says which it is.
    expect(tabs().map((t) => t.tabIndex)).toEqual([-1, -1, 0]);
    expect(panel().getByRole("tabpanel")).toHaveAttribute("aria-labelledby", tab("La yumba").id);
  });

  it("opens an item's own tab again whenever it's selected again", async () => {
    const user = await setup();
    const row = () => within(screen.getByRole("region", { name: "Tanda 1" })).getByText("La yumba");
    await user.click(row());
    await user.click(tab("Milonga"));
    // Another item, then back.
    await user.click(screen.getByText("Recuerdo"));
    await user.click(row());
    expect(open()).toBe("La yumba");
    // The same row clicked again.
    await user.click(tab("Milonga"));
    await user.click(row());
    expect(open()).toBe("La yumba");
    // Deselected, then selected again.
    await user.click(tab("Tanda 1"));
    await user.keyboard("{Escape}");
    await user.click(row());
    expect(open()).toBe("La yumba");
  });

  it("is as wide as the DJ left it, and the border beside it says so", async () => {
    usePreferencesStore.setState((s) => ({
      preferences: { ...s.preferences, sidePanelWidth: 420 },
    }));
    await setup();
    const aside = screen.getByRole("complementary", { name: "Details" });
    expect(aside.parentElement?.style.gridTemplateColumns).toContain("min(420px, 60%)");
    const border = screen.getByRole("separator", { name: "Side panel width" });
    expect(border).toHaveAttribute("aria-controls", aside.id);
    expect(border).toHaveAttribute("aria-valuenow", "420");
  });

  it("puts the columns back in their usual order from the Columns list above the tandas", async () => {
    usePreferencesStore.setState((s) => ({
      preferences: {
        ...s.preferences,
        trackColumns: ["preview", "time", "title", "orchestra", "singer", "year", "genre"],
      },
    }));
    const user = await setup();
    fakeBackend({ milonga_view: () => milonga(), ...settingsHandlers() });
    const cells = () =>
      within(screen.getByRole("table", { name: "Tanda 1 tracks" }))
        .getAllByRole("row")[1]
        .querySelectorAll("td");
    // The cells follow the headers: 🎧, then the time, then the title.
    expect(cells()[1].querySelector("button")).toHaveAccessibleName(/Preview/);
    expect(cells()[3]).toHaveTextContent("Recuerdo");
    // A right-click on a tanda's headers (no "Columns ▾": the owner's, 2026-12-28).
    expect(screen.queryByRole("button", { name: /Columns/ })).toBeNull();
    await user.pointer({
      keys: "[MouseRight]",
      target: within(screen.getByRole("table", { name: "Tanda 1 tracks" })).getAllByRole(
        "columnheader",
      )[0],
    });
    await user.click(screen.getByRole("button", { name: "Reset columns" }));
    expect(cells()[1]).toHaveTextContent("Recuerdo");
    expect(screen.getByRole("button", { name: "Reset columns" })).toBeDisabled();
  });

  it("shows the newer columns in every tanda only once asked", async () => {
    const user = await setup();
    const calls = fakeBackend({ milonga_view: () => milonga(), ...settingsHandlers() });
    const headers = () =>
      within(screen.getByRole("table", { name: "Tanda 1 tracks" }))
        .getAllByRole("columnheader")
        .map((th) => th.textContent);
    expect(headers()).not.toContain("Album");
    await user.pointer({
      keys: "[MouseRight]",
      target: within(screen.getByRole("table", { name: "Tanda 2 tracks" })).getAllByRole(
        "columnheader",
      )[2],
    });
    expect(screen.getByRole("dialog", { name: "Tanda columns" })).toBeInTheDocument();
    await user.click(screen.getByRole("checkbox", { name: "Album" }));
    // After the singer, where the usual order has it.
    expect(headers().slice(0, 5)).toEqual(["#", "Title", "Orchestra", "Singer", "Album"]);
    const saved = calls.filter((c) => c.cmd === "preferences_set");
    expect(
      (saved[saved.length - 1].args.preferences as { trackColumns: string[] }).trackColumns,
    ).toContain("album");
    expect(
      within(screen.getByRole("table", { name: "Tanda 1 tracks" })).getAllByText("Ausencia").length,
    ).toBeGreaterThan(0);
  });

  it("folds away with » to a strip, and opens again from it, the keyboard following", async () => {
    const user = await setup();
    const calls = fakeBackend({ milonga_view: () => milonga(), ...settingsHandlers() });
    await user.click(screen.getByRole("button", { name: "Hide the details" }));
    expect(screen.queryByRole("tablist", { name: "Sections" })).not.toBeInTheDocument();
    const open = screen.getByRole("button", { name: "Show the details" });
    expect(open).toHaveFocus();
    expect(open).toHaveAttribute("aria-expanded", "false");
    const saved = calls.filter((c) => c.cmd === "preferences_set");
    expect(saved[saved.length - 1].args.preferences).toMatchObject({ sidePanelCollapsed: true });
    await user.click(open);
    expect(screen.getByRole("tablist", { name: "Sections" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Hide the details" })).toHaveFocus();
  });

  it("never plays a track from a double-click in its comments' box", async () => {
    usePreferencesStore.setState((s) => ({
      preferences: { ...s.preferences, trackColumns: ["title", "comments"] },
    }));
    const user = await setup();
    const calls = fakeBackend({
      milonga_view: () => milonga(),
      ...settingsHandlers(),
      library_notes: () => ({}),
      library_set_comment: () => null,
    });
    const table = within(screen.getByRole("table", { name: "Tanda 1 tracks" }));
    await user.click(table.getByRole("button", { name: "Add comments on Recuerdo" }));
    const box = table.getByRole("textbox", { name: "Comments on Recuerdo" });
    await user.type(box, "Great intro");
    await user.dblClick(box);
    expect(calls.some((c) => c.cmd === "playback_play_from")).toBe(false);
    // Nor selects its row.
    expect(screen.getByText("Recuerdo", { selector: ".title-text" }).closest("tr")).toHaveAttribute(
      "aria-selected",
      "false",
    );
  });

  it("goes back to the milonga's tab alone when nothing is selected", async () => {
    const user = await setup();
    await user.click(screen.getByText("La yumba"));
    await user.keyboard("{Escape}");
    expect(names()).toEqual(["Milonga"]);
    expect(panel().getByText("The display's section")).toBeInTheDocument();
  });
});
