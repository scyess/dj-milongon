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

  it("puts the columns back in their usual order with the button above the tandas", async () => {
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
    await user.click(screen.getByRole("button", { name: "Reset columns" }));
    expect(cells()[1]).toHaveTextContent("Recuerdo");
    // Not in the side panel: it's the tandas'.
    expect(panel().queryByRole("button", { name: "Reset columns" })).toBeNull();
    expect(screen.getByRole("button", { name: "Reset columns" })).toBeDisabled();
  });

  it("goes back to the milonga's tab alone when nothing is selected", async () => {
    const user = await setup();
    await user.click(screen.getByText("La yumba"));
    await user.keyboard("{Escape}");
    expect(names()).toEqual(["Milonga"]);
    expect(panel().getByText("The display's section")).toBeInTheDocument();
  });
});
