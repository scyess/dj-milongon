import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { TrackOverrides } from "../ipc/bindings/TrackOverrides";
import {
  createFakeDrop,
  fakeBackend,
  makeTanda,
  makeTrackView,
  makeView,
  sameItems,
} from "../test/milonga";
import {
  DEFAULT_PREFERENCES,
  initialPreferencesState,
  usePreferencesStore,
} from "../settings/preferencesStore";
import { settingsHandlers } from "../test/settings";
import { initialCortinaFolderState, useCortinaFolderStore } from "./cortinaFolderStore";
import { MilongaPane } from "./MilongaPane";
import { initialMilongaState, useMilongaStore } from "./milongaStore";
import { OWN_KEYS_ATTRIBUTE } from "../shared/ownArea";
import { started } from "../test/player";

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

/** Two tandas; tanda 1's second track can carry overrides; one cortina filled. */
function milonga(laYumbaOverrides: TrackOverrides = {}): MilongaView {
  const first = makeTanda(["Recuerdo", "La yumba"]);
  first.tracks[1] = makeTrackView({ title: "La yumba" }, false, laYumbaOverrides);
  return makeView({
    dirty: true,
    tandas: [first, makeTanda(["Bahía Blanca"], { orchestra: "Carlos Di Sarli" })],
    cortinas: [makeTrackView({ title: "Fly me to the moon", orchestra: "Frank Sinatra" })],
  });
}

type Handlers = Parameters<typeof fakeBackend>[0];

async function setup(view: MilongaView, handlers: Handlers = {}) {
  const user = userEvent.setup();
  const calls = fakeBackend({ milonga_view: () => view, milonga_edit: () => view, ...handlers });
  render(<MilongaPane />);
  await screen.findByRole("region", { name: "Tanda 1" });
  return { user, calls };
}

const edits = (calls: ReturnType<typeof fakeBackend>) =>
  calls.filter((c) => c.cmd === "milonga_edit").map((c) => c.args.edit);

const panel = () => screen.getByRole("complementary", { name: "Details" });

async function selectTrack(user: ReturnType<typeof userEvent.setup>, title: string) {
  await user.click(screen.getByText(title));
  return within(panel());
}

describe("the side panel", () => {
  beforeEach(() => useMilongaStore.setState(initialMilongaState));

  it("invites the DJ to select something", async () => {
    await setup(milonga());
    expect(
      within(panel()).getByText(/Select a track, a tanda header or a cortina/),
    ).toBeInTheDocument();
  });

  it("says which tag each field is read from, in a tooltip by its label", async () => {
    const view = milonga();
    const sources = {
      title: null,
      orchestra: { kind: "albumArtist" as const },
      singer: { kind: "grouping" as const },
      album: null,
      year: { kind: "date" as const },
      genre: null,
    };
    view.tandas[0].tracks[1] = makeTrackView({ title: "La yumba", sources });
    view.tandas[1].tracks[0] = makeTrackView({ title: "Bahía Blanca" }, true);
    const { user, calls } = await setup(view);
    const details = await selectTrack(user, "La yumba");
    expect(details.getByRole("textbox", { name: "Singer" })).toHaveAccessibleDescription(
      "From the Grouping tag in the original file",
    );
    expect(details.getByRole("textbox", { name: "Orchestra" })).toHaveAccessibleDescription(
      "From the Album Artist tag in the original file",
    );
    const tip = details.getAllByText("ⓘ")[0];
    expect(tip).toHaveAttribute("data-tip", "From the Album Artist tag in the original file");
    // No ⓘ where no tag has a value (the title is then the file's name).
    expect(details.getByRole("textbox", { name: "Title" })).not.toHaveAccessibleDescription();
    expect(details.getByRole("textbox", { name: "Genre" })).not.toHaveAccessibleDescription();
    expect(details.getAllByText("ⓘ")).toHaveLength(3);

    // An edit hides the file's value, but the ⓘ still tells where it is.
    await user.clear(details.getByRole("textbox", { name: "Singer" }));
    await user.tab();
    await waitFor(() => expect(edits(calls)).toHaveLength(1));
    expect(details.getByRole("textbox", { name: "Singer" })).toHaveAccessibleDescription(
      "From the Grouping tag in the original file",
    );

    // A missing file has no tags to tell about.
    const missing = await selectTrack(user, "Bahía Blanca");
    expect(missing.queryByText("ⓘ")).not.toBeInTheDocument();
  });

  it("shows the selected track's fields", async () => {
    const { user } = await setup(milonga());
    const details = await selectTrack(user, "La yumba");
    expect(details.getByRole("heading", { name: "La yumba" })).toBeInTheDocument();
    expect(details.getByLabelText("Singer")).toHaveValue("Alberto Morán");
    expect(details.getByLabelText("Year")).toHaveValue("1944");
    const row = within(screen.getByRole("region", { name: "Tanda 1" }))
      .getByText("La yumba")
      .closest("tr");
    expect(row).toHaveAttribute("aria-selected", "true");
  });

  it("saves an edit as an override when the DJ presses Enter", async () => {
    const { user, calls } = await setup(milonga());
    const details = await selectTrack(user, "La yumba");

    await user.clear(details.getByLabelText("Singer"));
    await user.type(details.getByLabelText("Singer"), "Roberto Chanel{Enter}");

    await waitFor(() => expect(edits(calls)).toHaveLength(1));
    expect(edits(calls)[0]).toEqual({
      kind: "setTrackOverrides",
      at: { tanda: 0, index: 1 },
      overrides: { singer: "Roberto Chanel" },
    });
  });

  it("hides a value when the field is emptied", async () => {
    const { user, calls } = await setup(milonga());
    const details = await selectTrack(user, "La yumba");

    await user.clear(details.getByLabelText("Singer"));
    await user.tab();

    await waitFor(() => expect(edits(calls)).toHaveLength(1));
    expect(edits(calls)[0]).toMatchObject({ overrides: { singer: "" } });
  });

  it("drops the override when the file's value is typed back", async () => {
    const { user, calls } = await setup(milonga({ singer: "Roberto Chanel" }));
    const details = await selectTrack(user, "La yumba");
    expect(details.getByLabelText("Singer")).toHaveValue("Roberto Chanel");
    expect(details.getByText("File: Alberto Morán")).toBeInTheDocument();

    await user.clear(details.getByLabelText("Singer"));
    await user.type(details.getByLabelText("Singer"), "Alberto Morán{Enter}");

    await waitFor(() => expect(edits(calls)).toHaveLength(1));
    expect(edits(calls)[0]).toMatchObject({ overrides: { singer: null } });
  });

  it("resets an override with its reset button", async () => {
    const { user, calls } = await setup(milonga({ singer: "Roberto Chanel", year: 1946 }));
    const details = await selectTrack(user, "La yumba");

    await user.click(details.getByRole("button", { name: "Reset Singer" }));

    await waitFor(() => expect(edits(calls)).toHaveLength(1));
    expect(edits(calls)[0]).toMatchObject({ overrides: { singer: null, year: 1946 } });
  });

  it("edits and resets a title and a year", async () => {
    const { user, calls } = await setup(milonga({ title: "Yumba", year: 1946 }));
    const details = await selectTrack(user, "Yumba");

    await user.clear(details.getByLabelText("Title"));
    await user.type(details.getByLabelText("Title"), "La yumba (1946){Enter}");
    await user.click(details.getByRole("button", { name: "Reset Year" }));
    await user.click(details.getByRole("button", { name: "Reset Title" }));

    await waitFor(() => expect(edits(calls)).toHaveLength(3));
    const sent = edits(calls).map((e) => (e as { overrides: TrackOverrides }).overrides);
    expect(sent).toEqual([
      { title: "La yumba (1946)", year: 1946 },
      { title: "Yumba", year: null },
      { title: null, year: 1946 },
    ]);
  });

  it("puts the value back on Escape, without saving", async () => {
    const { user, calls } = await setup(milonga());
    const details = await selectTrack(user, "La yumba");

    await user.type(details.getByLabelText("Singer"), " y su orquesta{Escape}");

    expect(details.getByLabelText("Singer")).toHaveValue("Alberto Morán");
    expect(edits(calls)).toHaveLength(0);
  });

  it("refuses a year that isn't one", async () => {
    const { user, calls } = await setup(milonga());
    const details = await selectTrack(user, "La yumba");

    await user.clear(details.getByLabelText("Year"));
    await user.type(details.getByLabelText("Year"), "46{Enter}");

    expect(details.getByText("Enter a four-digit year.")).toBeInTheDocument();
    expect(edits(calls)).toHaveLength(0);
  });

  it("edits a tanda's header from its panel", async () => {
    const { user, calls } = await setup(milonga());
    await user.click(screen.getByRole("heading", { name: "Tanda 1" }));
    const details = within(panel());
    expect(details.getByLabelText("Years")).toHaveValue("1944");

    await user.clear(details.getByLabelText("Years"));
    await user.type(details.getByLabelText("Years"), "1940s{Enter}");

    await waitFor(() => expect(edits(calls)).toHaveLength(1));
    expect(edits(calls)[0]).toEqual({
      kind: "setTandaOverrides",
      index: 0,
      overrides: { years: "1940s" },
    });
  });
});

describe("an edited tanda field", () => {
  beforeEach(() => useMilongaStore.setState(initialMilongaState));

  it("isn't marked and has no way back: it's the milonga's own", async () => {
    const view = milonga();
    const tanda = view.tandas[0];
    tanda.info = { ...tanda.info, years: "1940s", style: "Nuevo" };
    tanda.overrides = { years: "1940s", style: "Nuevo" };
    const { user } = await setup(view);
    await user.click(screen.getByRole("heading", { name: "Tanda 1" }));
    const details = within(panel());
    expect(details.getByLabelText("Years")).toHaveValue("1940s");
    expect(details.queryByRole("button", { name: /Reset/ })).not.toBeInTheDocument();
    expect(details.queryByText(/From tracks/)).not.toBeInTheDocument();
    expect(panel().querySelector(".overridden")).toBeNull();
  });

  it("follows the tracks again once their value is typed back", async () => {
    const view = milonga();
    const tanda = view.tandas[0];
    tanda.info = { ...tanda.info, years: "1940s" };
    tanda.overrides = { years: "1940s" };
    const { user, calls } = await setup(view);
    await user.click(screen.getByRole("heading", { name: "Tanda 1" }));
    const years = within(panel()).getByLabelText("Years");
    await user.clear(years);
    await user.type(years, "1944{Enter}");
    await waitFor(() => expect(edits(calls)).toHaveLength(1));
    expect(edits(calls)[0]).toEqual({
      kind: "setTandaOverrides",
      index: 0,
      overrides: { years: null },
    });
  });
});

describe("year and style", () => {
  beforeEach(() => useMilongaStore.setState(initialMilongaState));

  it("hides a wrong year, which can then be written to the file", async () => {
    const shown = milonga();
    const hidden = sameItems(shown, milonga({ year: "" }));
    const { user, calls } = await setup(shown, { milonga_edit: () => hidden });
    const details = await selectTrack(user, "La yumba");
    expect(
      details.getByRole("button", { name: "Write changes back to original file" }),
    ).toBeDisabled();

    await user.clear(details.getByLabelText("Year"));
    await user.tab();

    await waitFor(() => expect(edits(calls)).toHaveLength(1));
    expect(edits(calls)[0]).toMatchObject({ overrides: { year: "" } });
    await waitFor(() =>
      expect(
        within(panel()).getByRole("button", { name: "Write changes back to original file" }),
      ).toBeEnabled(),
    );
    expect(within(panel()).getByText("File: 1944")).toBeInTheDocument();
    // Marked as edited, with ↺, and shown as hidden rather than missing.
    const year = within(panel()).getByLabelText("Year");
    expect(year).toHaveAttribute("placeholder", "(hidden)");
    expect(year.closest(".panel-field")).toHaveClass("overridden");
    expect(within(panel()).getByRole("button", { name: "Reset Year" })).toBeInTheDocument();

    // A wrong year in its place: the error replaces the note on the file's.
    await user.type(year, "46");
    expect(within(panel()).getByText("Enter a four-digit year.")).toBeInTheDocument();
    expect(within(panel()).queryByText("File: 1944")).not.toBeInTheDocument();
  });

  it("has no style on tracks", async () => {
    const { user } = await setup(milonga());
    const details = await selectTrack(user, "La yumba");
    expect(details.queryByLabelText("Style")).not.toBeInTheDocument();
    expect(screen.queryByRole("columnheader", { name: "Style" })).not.toBeInTheDocument();
  });

  it("sets a tanda's style from a list, Traditional by default", async () => {
    const { user, calls } = await setup(milonga());
    await user.click(screen.getByRole("heading", { name: "Tanda 1" }));
    const style = within(panel()).getByLabelText("Style");
    expect(style).toHaveValue("Traditional");

    await user.selectOptions(style, "Nuevo");

    await waitFor(() =>
      expect(edits(calls)).toEqual([
        { kind: "setTandaOverrides", index: 0, overrides: { style: "Nuevo" } },
      ]),
    );
  });

  it("can have no style at all", async () => {
    const { user, calls } = await setup(milonga());
    await user.click(screen.getByRole("heading", { name: "Tanda 1" }));
    await user.selectOptions(within(panel()).getByLabelText("Style"), "None");
    await waitFor(() =>
      expect(edits(calls)).toEqual([
        { kind: "setTandaOverrides", index: 0, overrides: { style: "" } },
      ]),
    );
  });

  it("shows None for a tanda with no style", async () => {
    const plain = milonga();
    plain.tandas[0].info.style = null;
    plain.tandas[0].overrides = { style: "" };
    const { user } = await setup(plain);
    await user.click(screen.getByRole("heading", { name: "Tanda 1" }));
    expect(within(panel()).getByLabelText("Style")).toHaveDisplayValue("None");
  });

  it("goes back to the default when Traditional is chosen again", async () => {
    const nuevo = milonga();
    nuevo.tandas[0].info.style = "Nuevo";
    nuevo.tandas[0].overrides = { style: "Nuevo" };
    const { user, calls } = await setup(nuevo);
    await user.click(screen.getByRole("heading", { name: "Tanda 1" }));

    await user.selectOptions(within(panel()).getByLabelText("Style"), "Traditional");

    await waitFor(() => expect(edits(calls)).toHaveLength(1));
    expect(edits(calls)[0]).toMatchObject({ overrides: { style: null } });
  });

  it("has no move buttons: tracks and tandas are moved by dragging", async () => {
    const { user } = await setup(milonga());
    await selectTrack(user, "La yumba");
    expect(within(panel()).queryByRole("button", { name: /Move/ })).not.toBeInTheDocument();
    expect(within(panel()).getByRole("button", { name: "Remove track" })).toBeInTheDocument();
  });
});

describe("Write changes back to original file", () => {
  beforeEach(() => useMilongaStore.setState(initialMilongaState));

  it("is only available once a track has edits", async () => {
    const { user } = await setup(milonga());
    const details = await selectTrack(user, "La yumba");
    expect(
      details.getByRole("button", { name: "Write changes back to original file" }),
    ).toBeDisabled();
  });

  it("asks first, then writes the track's tags", async () => {
    const shown = milonga({ singer: "Roberto Chanel" });
    const written = sameItems(shown, milonga());
    const { user, calls } = await setup(shown, {
      "plugin:dialog|message": () => "Write",
      milonga_write_tags: () => written,
    });
    const details = await selectTrack(user, "La yumba");

    await user.click(details.getByRole("button", { name: "Write changes back to original file" }));

    expect(await screen.findByText("Written to the tags of “La yumba.mp3”.")).toBeInTheDocument();
    // Still on the track, now without changes to write.
    expect(
      within(panel()).getByRole("button", { name: "Write changes back to original file" }),
    ).toBeDisabled();
    const write = calls.find((c) => c.cmd === "milonga_write_tags");
    expect(write?.args).toEqual({ at: { tanda: 0, index: 1 } });
    const question = calls.find((c) => c.cmd === "plugin:dialog|message");
    expect(String(question?.args.message)).toContain("1 change");
  });

  it("edits several tracks together, and writes them all after asking once", async () => {
    const shown = milonga({ singer: "Roberto Chanel" });
    const { user, calls } = await setup(shown, {
      "plugin:dialog|message": () => "Write",
      milonga_write_tags: () => shown,
    });
    await user.click(screen.getByText("Recuerdo"));
    await user.keyboard("{Control>}");
    await user.click(screen.getByText("La yumba"));
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    await user.keyboard("{/Control}");
    const details = within(panel());
    expect(details.getByText(/the cortina isn't changed/)).toBeInTheDocument();
    // Shared: shown; different: empty, "Mixed".
    expect(details.getByLabelText("Orchestra")).toHaveValue("Osvaldo Pugliese");
    expect(details.getByLabelText("Singer")).toHaveValue("");
    expect(details.getByLabelText("Singer")).toHaveAttribute("placeholder", "Mixed");

    await user.type(details.getByLabelText("Genre"), "{Control>}a{/Control}Vals{Enter}");
    await waitFor(() => expect(edits(calls)).toHaveLength(1));
    expect(edits(calls)[0]).toEqual({
      kind: "setTracksField",
      field: "genre",
      changes: [
        { id: shown.tandas[0].tracks[0].id, overrides: { genre: "Vals" } },
        { id: shown.tandas[0].tracks[1].id, overrides: { genre: "Vals" } },
      ],
    });
    // A Mixed field can be cleared for all; not the title (Mixed here too).
    expect(
      details.queryByRole("button", { name: "Clear Title for all selected tracks" }),
    ).toBeNull();
    expect(
      details.queryByRole("button", { name: "Clear Orchestra for all selected tracks" }),
      "shared: emptied by typing",
    ).toBeNull();
    await user.click(details.getByRole("button", { name: "Clear Singer for all selected tracks" }));
    await waitFor(() => expect(edits(calls)).toHaveLength(2));
    expect(edits(calls)[1]).toEqual({
      kind: "setTracksField",
      field: "singer",
      changes: [
        { id: shown.tandas[0].tracks[0].id, overrides: { singer: "" } },
        { id: shown.tandas[0].tracks[1].id, overrides: { singer: "" } },
      ],
    });
    calls.splice(0, calls.length);

    // ↺ (La yumba's singer is edited) is for all of them.
    await user.click(details.getByRole("button", { name: "Reset Singer for all selected tracks" }));
    await waitFor(() => expect(edits(calls)).toHaveLength(1));
    expect(edits(calls)[0]).toEqual({
      kind: "setTracksField",
      field: "singer",
      changes: [
        { id: shown.tandas[0].tracks[0].id, overrides: {} },
        { id: shown.tandas[0].tracks[1].id, overrides: {} },
      ],
    });

    // Only La yumba has edits (in this view): written alone, as one track is.
    await user.click(
      details.getByRole("button", { name: "Write changes back to 1 original file" }),
    );
    await waitFor(() => expect(calls.some((c) => c.cmd === "milonga_write_tags")).toBe(true));
  });

  it("asks once, naming how many files, before writing several", async () => {
    const view = milonga({ singer: "Roberto Chanel" });
    view.tandas[0].tracks[0] = makeTrackView({ title: "Recuerdo" }, false, { genre: "Vals" });
    const { user, calls } = await setup(view, {
      "plugin:dialog|message": () => "Write",
      milonga_write_tags: () => view,
    });
    await user.click(screen.getByText("Recuerdo"));
    await user.keyboard("{Shift>}");
    await user.click(screen.getByText("La yumba"));
    await user.keyboard("{/Shift}");
    await user.click(
      within(panel()).getByRole("button", { name: "Write changes back to 2 original files" }),
    );
    // (This fake's view keeps the edits: said too.)
    expect(
      await screen.findByText(/^Written to the tags of 2 files\. 2 edits/),
    ).toBeInTheDocument();
    const questions = calls.filter((c) => c.cmd === "plugin:dialog|message");
    expect(questions).toHaveLength(1);
    expect(String(questions[0].args.message)).toContain("2 changes into the tags of 2 files");
    expect(calls.filter((c) => c.cmd === "milonga_write_tags").map((c) => c.args)).toEqual([
      { at: { tanda: 0, index: 0 } },
      { at: { tanda: 0, index: 1 } },
    ]);
  });

  it("writes nothing if the DJ cancels", async () => {
    const { user, calls } = await setup(milonga({ singer: "Roberto Chanel" }), {
      "plugin:dialog|message": () => "Cancel",
    });
    const details = await selectTrack(user, "La yumba");

    await user.click(details.getByRole("button", { name: "Write changes back to original file" }));

    await waitFor(() => expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(true));
    expect(calls.some((c) => c.cmd === "milonga_write_tags")).toBe(false);
  });
});

describe("removing", () => {
  beforeEach(() => useMilongaStore.setState(initialMilongaState));

  it("removes the selected track with the Delete key", async () => {
    const { user, calls } = await setup(milonga());
    await selectTrack(user, "Recuerdo");

    await user.keyboard("{Delete}");

    await waitFor(() => expect(edits(calls)).toHaveLength(1));
    expect(edits(calls)[0]).toEqual({ kind: "removeTrack", at: { tanda: 0, index: 0 } });
  });

  it("leaves Delete and Ctrl+A to an area with keys of its own (the library)", async () => {
    const { user, calls } = await setup(milonga());
    await selectTrack(user, "Recuerdo");
    const library = document.createElement("button");
    library.setAttribute(OWN_KEYS_ATTRIBUTE, "");
    document.body.append(library);
    library.focus();
    await user.keyboard("{Delete}{Control>}a{/Control}");
    expect(edits(calls)).toHaveLength(0);
    // Still only the one row selected.
    const selected = screen
      .getAllByRole("row")
      .filter((row) => row.getAttribute("aria-selected") === "true");
    expect(selected).toHaveLength(1);
    expect(selected[0]).toHaveTextContent("Recuerdo");
    library.remove();
  });

  it("selects several rows with Ctrl and Shift, all with Ctrl+A, and removes them with Delete", async () => {
    const view = milonga();
    const { user, calls } = await setup(view);
    const selected = () =>
      screen
        .getAllByRole("row")
        .filter((row) => row.getAttribute("aria-selected") === "true")
        .map((row) => row.textContent);
    await user.click(screen.getByText("Recuerdo"));
    await user.keyboard("{Control>}");
    await user.click(screen.getByText("Bahía Blanca"));
    await user.keyboard("{/Control}");
    expect(selected()).toHaveLength(2);
    expect(within(panel()).getByRole("heading", { name: "2 tracks selected" })).toBeInTheDocument();
    // A tanda's header with Ctrl or Shift: nothing.
    await user.keyboard("{Shift>}");
    await user.click(screen.getByRole("heading", { name: "Tanda 2" }));
    // Shift: every row from the last clicked, the cortina too.
    await user.click(screen.getByText("La yumba"));
    await user.keyboard("{/Shift}");
    expect(
      within(panel()).getByRole("heading", { name: "2 tracks, 1 cortina selected" }),
    ).toBeInTheDocument();
    await user.keyboard("{Control>}a{/Control}");
    expect(
      within(panel()).getByRole("heading", { name: "3 tracks, 1 cortina selected" }),
    ).toBeInTheDocument();

    await user.keyboard("{Delete}");
    await waitFor(() => expect(edits(calls)).toHaveLength(1));
    expect(edits(calls)[0]).toEqual({
      kind: "removeItems",
      ids: [
        view.tandas[0].tracks[0].id,
        view.tandas[0].tracks[1].id,
        view.cortinaIds[0],
        view.tandas[1].tracks[0].id,
      ],
    });
  });

  it("clears the empty tandas on request", async () => {
    const view = { ...milonga(), canClearEmptyTandas: true };
    const { user, calls } = await setup(view);
    await user.click(screen.getByRole("button", { name: "Clear empty tandas" }));
    await waitFor(() => expect(edits(calls)).toEqual([{ kind: "clearEmptyTandas" }]));
  });

  it("doesn't remove anything when Delete is pressed while typing", async () => {
    const { user, calls } = await setup(milonga());
    const details = await selectTrack(user, "Recuerdo");
    await user.click(details.getByLabelText("Singer"));

    await user.keyboard("{Backspace}");

    expect(edits(calls)).toHaveLength(0);
  });

  it("asks before removing a tanda that has tracks", async () => {
    const { user, calls } = await setup(milonga(), { "plugin:dialog|message": () => "Cancel" });
    await user.click(screen.getByRole("heading", { name: "Tanda 2" }));

    await user.click(within(panel()).getByRole("button", { name: "Remove tanda" }));

    await waitFor(() => expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(true));
    expect(edits(calls)).toHaveLength(0);
  });

  it("removes the tanda once confirmed", async () => {
    const { user, calls } = await setup(milonga(), { "plugin:dialog|message": () => "Remove" });
    await user.click(screen.getByRole("heading", { name: "Tanda 2" }));

    await user.keyboard("{Delete}");

    await waitFor(() => expect(edits(calls)).toEqual([{ kind: "removeTanda", index: 1 }]));
  });

  it("removes a tanda with its ×, without selecting it, asking first as Remove tanda does", async () => {
    let answer = "Cancel";
    const { user, calls } = await setup(milonga(), { "plugin:dialog|message": () => answer });
    const remove = screen.getByRole("button", { name: "Remove Tanda 2" });

    await user.click(remove);
    await waitFor(() => expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(true));
    expect(edits(calls)).toHaveLength(0);
    // The click stays the ×'s: the tanda isn't selected.
    expect(within(panel()).queryByRole("button", { name: "Remove tanda" })).toBeNull();

    answer = "Remove";
    await user.click(remove);
    await waitFor(() => expect(edits(calls)).toEqual([{ kind: "removeTanda", index: 1 }]));
  });

  it("removes a tanda once for a double-click on its ×", async () => {
    const shown = milonga();
    // As Rust does: the tanda goes (its id with it).
    const without = makeView({ tandas: shown.tandas.slice(1) });
    // The question stays up until answered: both clicks are in by then.
    let answer: (label: string) => void = () => {};
    const { user, calls } = await setup(shown, {
      "plugin:dialog|message": () => new Promise((resolve) => (answer = resolve)),
      milonga_edit: () => without,
    });
    await user.dblClick(screen.getByRole("button", { name: "Remove Tanda 1" }));
    answer("Remove");
    await waitFor(() => expect(edits(calls)).toEqual([{ kind: "removeTanda", index: 0 }]));
    // The second click's turn came after: its tanda was gone, so no second
    // question, and no second removal.
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(edits(calls)).toHaveLength(1);
    expect(calls.filter((c) => c.cmd === "plugin:dialog|message")).toHaveLength(1);
  });

  it("mentions the tanda's cortina only if one would be lost, as Rust says", async () => {
    const view = milonga();
    view.tandas[0] = { ...view.tandas[0], removalLosesCortina: true };
    view.tandas[1] = { ...view.tandas[1], removalLosesCortina: false };
    const { user, calls } = await setup(view, { "plugin:dialog|message": () => "Cancel" });
    const asked = () =>
      calls.filter((c) => c.cmd === "plugin:dialog|message").map((c) => c.args.message);

    await user.click(screen.getByRole("button", { name: "Remove Tanda 1" }));
    await user.click(screen.getByRole("button", { name: "Remove Tanda 2" }));
    await waitFor(() =>
      expect(asked()).toEqual([
        "Remove Tanda 1 and its cortina from the milonga?",
        "Remove Tanda 2 from the milonga?",
      ]),
    );
  });

  it("asks before removing an empty tanda whose cortina would go with it", async () => {
    const view = milonga();
    view.tandas[1] = { ...view.tandas[1], tracks: [], removalLosesCortina: true };
    const { user, calls } = await setup(view, { "plugin:dialog|message": () => "Cancel" });
    await user.click(screen.getByRole("button", { name: "Remove Tanda 2" }));
    await waitFor(() =>
      expect(
        calls.filter((c) => c.cmd === "plugin:dialog|message").map((c) => c.args.message),
      ).toEqual(["Remove Tanda 2 and its cortina from the milonga?"]),
    );
    expect(edits(calls)).toHaveLength(0);
  });

  it("removes an empty tanda with its × without asking", async () => {
    const view = milonga();
    view.tandas[1] = { ...view.tandas[1], tracks: [] };
    const { user, calls } = await setup(view);
    await user.click(screen.getByRole("button", { name: "Remove Tanda 2" }));
    await waitFor(() => expect(edits(calls)).toEqual([{ kind: "removeTanda", index: 1 }]));
    expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(false);
  });

  it("empties a cortina slot", async () => {
    const { user, calls } = await setup(milonga());

    await user.click(screen.getByRole("button", { name: "Remove cortina 1" }));

    await waitFor(() => expect(edits(calls)).toEqual([{ kind: "clearCortina", slot: 0 }]));
  });

  it("removes the selected track with its tab's ❌, by its id", async () => {
    const shown = milonga();
    const { user, calls } = await setup(shown);
    const details = await selectTrack(user, "La yumba");
    await user.click(details.getByRole("button", { name: "Remove track" }));
    await waitFor(() =>
      expect(edits(calls)).toEqual([{ kind: "removeItems", ids: [shown.tandas[0].tracks[1].id] }]),
    );
  });

  it("removes the Tanda tab's tanda with its ❌, not the track selected", async () => {
    const { user, calls } = await setup(milonga(), { "plugin:dialog|message": () => "Remove" });
    const details = await selectTrack(user, "La yumba");
    await user.click(details.getByRole("tab", { name: "Tanda 1" }));
    await user.click(within(panel()).getByRole("button", { name: "Remove tanda" }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(true));
    await waitFor(() => expect(edits(calls)).toEqual([{ kind: "removeTanda", index: 0 }]));
  });

  it("empties a selected cortina slot with its panel button", async () => {
    const { user, calls } = await setup(milonga());
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    await user.click(within(panel()).getByRole("button", { name: "Empty this slot" }));
    await waitFor(() => expect(edits(calls)).toEqual([{ kind: "clearCortina", slot: 0 }]));
  });

  it("deselects with Escape", async () => {
    const { user } = await setup(milonga());
    await selectTrack(user, "Recuerdo");

    await user.keyboard("{Escape}");

    expect(
      within(panel()).getByText(/Select a track, a tanda header or a cortina/),
    ).toBeInTheDocument();
  });
});

describe("naming a tanda", () => {
  beforeEach(() => useMilongaStore.setState(initialMilongaState));

  it("renames a tanda from its header, its field opening empty with its number as a hint", async () => {
    const { user, calls } = await setup(milonga());
    const name = () => within(screen.getByRole("region", { name: "Tanda 2" }));
    await user.click(name().getByRole("button", { name: "Tanda 2" }));
    // Selected too, so its tab shows the tanda being renamed.
    expect(within(panel()).getByRole("heading", { name: "Tanda 2" })).toBeInTheDocument();
    const field = screen.getByRole("textbox", { name: "Tanda name" });
    expect(field).toHaveValue("");
    expect(field).toHaveAttribute("placeholder", "Tanda 2");
    await user.type(field, "  Di Sarli set {Enter}");
    await waitFor(() =>
      expect(edits(calls)).toEqual([{ kind: "setTandaName", index: 1, name: "Di Sarli set" }]),
    );
    // Opened and left empty: nothing. Escape: nothing.
    await user.click(name().getByRole("button", { name: "Tanda 2" }));
    await user.keyboard("{Enter}");
    await user.click(name().getByRole("button", { name: "Tanda 2" }));
    await user.type(screen.getByRole("textbox", { name: "Tanda name" }), "x{Escape}");
    expect(edits(calls)).toHaveLength(1);
  });

  it("goes back to its number when its name is emptied", async () => {
    const view = milonga();
    view.tandas[1] = { ...view.tandas[1], name: "Di Sarli set", label: "Di Sarli set" };
    const { user, calls } = await setup(view);
    const header = within(screen.getByRole("region", { name: "Di Sarli set" }));
    await user.click(header.getByRole("button", { name: "Di Sarli set" }));
    const field = screen.getByRole("textbox", { name: "Tanda name" });
    expect(field).toHaveValue("Di Sarli set");
    await user.clear(field);
    await user.keyboard("{Enter}");
    await waitFor(() =>
      expect(edits(calls)).toEqual([{ kind: "setTandaName", index: 1, name: null }]),
    );
  });

  it("renames a tanda from its tab's heading too", async () => {
    const { user, calls } = await setup(milonga());
    await user.click(screen.getByRole("heading", { name: "Tanda 2" }));
    const heading = within(panel()).getByRole("heading", { name: "Tanda 2" });
    await user.click(within(heading).getByRole("button", { name: "Tanda 2" }));
    await user.type(
      within(panel()).getByRole("textbox", { name: "Tanda name" }),
      "{Control>}a{/Control}Vals{Enter}",
    );
    await waitFor(() =>
      expect(edits(calls)).toEqual([{ kind: "setTandaName", index: 1, name: "Vals" }]),
    );
  });

  it("goes by its name wherever it's named, others keeping their numbers", async () => {
    const view = milonga();
    view.tandas[1] = { ...view.tandas[1], name: "My Tanda", label: "My Tanda" };
    const { user } = await setup(view);
    expect(screen.getByRole("region", { name: "Tanda 1" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "My Tanda" })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Tanda 2" })).toBeNull();
    await user.click(screen.getByText(view.tandas[1].tracks[0].track.title));
    expect(within(panel()).getByRole("tab", { name: "My Tanda" })).toBeInTheDocument();
  });
});

describe("milonga settings", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    usePreferencesStore.setState(initialPreferencesState);
  });

  const settings = () => within(screen.getByRole("region", { name: "Milonga settings" }));

  it("chooses how much silence follows each track", async () => {
    const { user, calls } = await setup(milonga());
    expect(settings().getByLabelText("After each track of a tanda")).toHaveValue("none");
    await user.selectOptions(settings().getByLabelText("After each track of a tanda"), "Fixed gap");
    expect(edits(calls)).toEqual([{ kind: "setTrackGap", gap: { mode: "fixed", ms: 2000 } }]);
  });

  it("warns that a minimum gap may slow the controls, never the music", async () => {
    await setup({ ...milonga(), trackGap: { mode: "minimum", ms: 2000 } as const });
    const warning = settings().getByText(
      "This requires reading the next track, so it might cause delays in the controls and the display if your files are not local to your computer.",
    );
    expect(warning.tagName).toBe("STRONG");
    // The whole note, so a lost space between its sentences shows.
    expect(warning.parentElement).toHaveTextContent(
      "At least this much silence after each track of a tanda, counting the silence already in the files. This requires reading the next track, so it might cause delays in the controls and the display if your files are not local to your computer. This will not affect the audio playback.",
    );
    // Read out with the choice, for screen readers.
    expect(settings().getByLabelText("After each track of a tanda")).toHaveAccessibleDescription(
      /might cause delays in the controls/,
    );
  });

  it("gives no such warning for a fixed gap", async () => {
    await setup({ ...milonga(), trackGap: { mode: "fixed", ms: 2000 } as const });
    expect(settings().getByText(/This much silence is added/)).toBeInTheDocument();
    expect(settings().queryByText(/might cause delays/)).not.toBeInTheDocument();
  });

  it("edits the gap in seconds", async () => {
    const view = { ...milonga(), trackGap: { mode: "minimum", ms: 2000 } as const };
    const { user, calls } = await setup(view);
    const gap = settings().getByLabelText("Gap (seconds)");
    expect(gap).toHaveValue(2);
    await user.clear(gap);
    await user.type(gap, "2.5{Enter}");
    expect(edits(calls)).toEqual([{ kind: "setTrackGap", gap: { mode: "minimum", ms: 2500 } }]);
  });

  it("sets the milonga's own fade time", async () => {
    // A backend that keeps the fade time, as Rust does.
    let current = milonga();
    const { user, calls } = await setup(current, {
      milonga_edit: (args) => {
        current = { ...current, fadeMs: (args.edit as { ms: number }).ms };
        return current;
      },
    });
    // Looked up each time: the field is re-created when the value changes.
    const fade = () => settings().getByLabelText("Cortina fade (seconds)");
    expect(fade()).toHaveValue(3);
    expect(settings().queryByRole("button", { name: /Reset/ })).not.toBeInTheDocument();
    await user.clear(fade());
    await user.type(fade(), "5{Enter}");
    await waitFor(() => expect(fade()).toHaveValue(5));
    expect(edits(calls)).toEqual([{ kind: "setFadeMs", ms: 5000 }]);
  });

  it("turns on a cortina's fading by itself, at Settings' time, changes it and turns it off", async () => {
    let current = milonga();
    const { user, calls } = await setup(current, {
      milonga_edit: (args) => {
        current = { ...current, cortinaFadeAtMs: (args.edit as { ms: number | null }).ms };
        return current;
      },
    });
    act(() =>
      usePreferencesStore.setState({
        preferences: { ...DEFAULT_PREFERENCES, defaultCortinaFadeAtMs: 45_000 },
      }),
    );
    const on = () => settings().getByRole("checkbox", { name: "Cortina auto-fade" });
    const at = () => settings().getByLabelText("Fade after (seconds)");
    expect(on()).not.toBeChecked();
    expect(settings().queryByLabelText("Fade after (seconds)")).not.toBeInTheDocument();

    await user.click(on());
    await waitFor(() => expect(at()).toHaveValue(45));
    await user.clear(at());
    await user.type(at(), "50{Enter}");
    await waitFor(() => expect(at()).toHaveValue(50));
    await user.click(on());
    await waitFor(() => expect(on()).not.toBeChecked());
    expect(edits(calls)).toEqual([
      { kind: "setCortinaFadeAt", ms: 45_000 },
      { kind: "setCortinaFadeAt", ms: 50_000 },
      { kind: "setCortinaFadeAt", ms: null },
    ]);
  });

  it("sets this milonga's tracks per tanda", async () => {
    let current = milonga();
    const { user, calls } = await setup(current, {
      milonga_edit: (args) => {
        current = { ...current, tandaSizes: (args.edit as { sizes: [] }).sizes };
        return current;
      },
    });
    await user.click(settings().getByRole("button", { name: "Add a genre" }));
    await user.type(settings().getByRole("textbox", { name: "New genre" }), "Milonga{Enter}");
    await waitFor(() =>
      expect(settings().getByRole("textbox", { name: "Genre Milonga" })).toBeInTheDocument(),
    );
    expect(edits(calls)).toEqual([
      { kind: "setTandaSizes", sizes: [{ genre: "Milonga", tracks: 4 }] },
    ]);
  });

  it("refuses times out of range", async () => {
    const { user, calls } = await setup(milonga());
    const fade = settings().getByLabelText("Cortina fade (seconds)");
    await user.clear(fade);
    await user.type(fade, "90");
    expect(settings().getByText("Enter 0.5 to 30 seconds.")).toBeInTheDocument();
    await user.tab();
    expect(edits(calls)).toEqual([]);
    expect(fade).toHaveValue(3);
  });
});

describe("a selected cortina", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    usePreferencesStore.setState(initialPreferencesState);
    useCortinaFolderStore.setState(initialCortinaFolderState);
  });

  /** The DJ has chosen `folder` in Settings. */
  const chosen = (folder: string | null) =>
    act(() =>
      usePreferencesStore.setState({
        preferences: { ...usePreferencesStore.getState().preferences, cortinaFolder: folder },
      }),
    );

  it("shows its title and artist, read-only", async () => {
    const { user } = await setup(milonga());
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    // The open tab's content (the tab itself is named after the cortina).
    const details = within(within(panel()).getByRole("tabpanel"));
    expect(details.getByRole("heading", { name: "Cortina 1" })).toBeInTheDocument();
    expect(details.getByText("Fly me to the moon")).toBeInTheDocument();
    expect(details.getByText("Frank Sinatra")).toBeInTheDocument();
    expect(details.queryByRole("textbox")).not.toBeInTheDocument();
  });

  it("is emptied with Delete, and stays selected", async () => {
    const { user, calls } = await setup(milonga());
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    await user.keyboard("{Delete}");
    expect(edits(calls)).toEqual([{ kind: "clearCortina", slot: 0 }]);
    expect(within(panel()).getByRole("heading", { name: "Cortina 1" })).toBeInTheDocument();
  });

  const folderTrack = (title: string, orchestra: string | null = null) => ({
    ...makeTrackView({ title, orchestra }).track,
    path: `/Cortinas/${title}.mp3`,
  });
  const inFolder = (tracks: ReturnType<typeof folderTrack>[]) => () => ({
    folder: "/Cortinas",
    missing: false,
    error: null,
    tracks,
  });

  it("offers the cortina folder's files: previews one, and puts one in the slot", async () => {
    chosen("/Cortinas");
    const shown = milonga();
    const { user, calls } = await setup(shown, {
      cortina_folder: inFolder([
        folderTrack("Fly me to the moon"),
        folderTrack("Rock around", "Bill Haley"),
      ]),
      milonga_drop: () => ({ view: sameItems(shown, milonga()), added: 1, skipped: 0, unused: 0 }),
      preview_play: () => started(null),
    });
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    const list = within(
      await within(panel()).findByRole("list", { name: "From the cortina folder" }),
    );
    const rows = list.getAllByRole("listitem");
    expect(rows.map((r) => r.textContent)).toEqual([
      expect.stringContaining("Fly me to the moon"),
      expect.stringContaining("Rock aroundBill Haley3:01"),
    ]);

    await user.click(list.getByRole("button", { name: "Preview Rock around by Bill Haley" }));
    expect(calls.filter((c) => c.cmd === "preview_play").map((c) => c.args)).toEqual([
      { path: "/Cortinas/Rock around.mp3", allowSameAsMain: false },
    ]);
    await user.click(list.getByRole("button", { name: "Use Rock around by Bill Haley" }));
    expect(calls.filter((c) => c.cmd === "milonga_drop").map((c) => c.args)).toEqual([
      { paths: ["/Cortinas/Rock around.mp3"], target: { kind: "cortina", slot: 0 } },
    ]);
    // Still on the slot.
    await waitFor(() => expect(calls.some((c) => c.cmd === "milonga_drop")).toBe(true));
    expect(
      await within(panel()).findByRole("list", { name: "From the cortina folder" }),
    ).toBeInTheDocument();
  });

  it("sizes the list as saved, with a strip under it only when there's a list", async () => {
    chosen("/Cortinas");
    act(() =>
      usePreferencesStore.setState({
        preferences: { ...usePreferencesStore.getState().preferences, cortinaListHeight: 500 },
      }),
    );
    const { user } = await setup(milonga(), {
      ...settingsHandlers(),
      cortina_folder: inFolder([folderTrack("Fly me to the moon")]),
    });
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    const list = await within(panel()).findByRole("list", { name: "From the cortina folder" });
    expect(list).toHaveStyle({ height: "500px", maxHeight: "none" });
    const strip = within(panel()).getByRole("separator", { name: "Cortina list height" });
    expect(strip).toHaveAttribute("aria-controls", list.id);

    // Back to its usual height: the list's own style goes.
    await user.dblClick(strip);
    expect(list.style.height).toBe("");
  });

  it("sorts the list by a column header: ascending, descending, then the folder's order", async () => {
    chosen("/Cortinas");
    const { user, calls } = await setup(milonga(), {
      ...settingsHandlers(),
      cortina_folder: inFolder([
        { ...folderTrack("Rock around"), durationMs: 150_000 },
        { ...folderTrack("Ángel"), durationMs: 200_000 },
        { ...folderTrack("Bésame"), durationMs: 100_000 },
      ]),
    });
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    const list = await within(panel()).findByRole("list", { name: "From the cortina folder" });
    const order = () =>
      within(list)
        .getAllByRole("listitem")
        .map((row) => row.querySelector(".cortina-picker-title")?.textContent);
    const header = (name: RegExp) => within(panel()).getByRole("button", { name });
    expect(order()).toEqual(["Rock around", "Ángel", "Bésame"]);

    await user.click(header(/^Title/));
    expect(order()).toEqual(["Ángel", "Bésame", "Rock around"]);
    expect(header(/^Title/)).toHaveAccessibleName("Title, ascending");
    await user.click(header(/^Title/));
    expect(order()).toEqual(["Rock around", "Bésame", "Ángel"]);
    expect(header(/^Title/)).toHaveAccessibleName("Title, descending");
    // Another column: by it, ascending; the title's sort goes.
    await user.click(header(/^Time/));
    expect(order()).toEqual(["Bésame", "Rock around", "Ángel"]);
    expect(header(/^Title/)).toHaveAccessibleName("Title");
    await user.click(header(/^Time/));
    await user.click(header(/^Time/));
    expect(order()).toEqual(["Rock around", "Ángel", "Bésame"]);

    // Saved for the app, each time.
    const sorts = calls
      .filter((c) => c.cmd === "preferences_set")
      .map((c) => (c.args.preferences as { cortinaSort: unknown }).cortinaSort);
    expect(sorts).toEqual([
      { by: "title", descending: false },
      { by: "title", descending: true },
      { by: "time", descending: false },
      { by: "time", descending: true },
      null,
    ]);
  });

  it("starts sorted as saved", async () => {
    chosen("/Cortinas");
    act(() =>
      usePreferencesStore.setState({
        preferences: {
          ...usePreferencesStore.getState().preferences,
          cortinaSort: { by: "time", descending: true },
        },
      }),
    );
    const { user } = await setup(milonga(), {
      cortina_folder: inFolder([
        { ...folderTrack("Short"), durationMs: 100_000 },
        { ...folderTrack("Long"), durationMs: 300_000 },
      ]),
    });
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    const list = await within(panel()).findByRole("list", { name: "From the cortina folder" });
    const titles = within(list)
      .getAllByRole("listitem")
      .map((row) => row.querySelector(".cortina-picker-title")?.textContent);
    expect(titles).toEqual(["Long", "Short"]);
    const time = within(panel()).getByRole("button", { name: "Time, descending" });
    expect(time).toHaveAttribute("aria-controls", list.id);
  });

  it("shows no strip for an empty folder", async () => {
    chosen("/Cortinas");
    const { user } = await setup(milonga(), { cortina_folder: inFolder([]) });
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    await within(panel()).findByText(/No audio files in/);
    expect(within(panel()).queryByRole("separator", { name: "Cortina list height" })).toBeNull();
  });

  it("lists the folder now chosen, not the one before", async () => {
    const lists: Record<string, ReturnType<typeof folderTrack>[]> = {
      "/Old": [folderTrack("Old song")],
      "/New": [folderTrack("New song")],
    };
    const { user, calls } = await setup(milonga(), {
      cortina_folder: ({ folder }) => ({
        folder,
        missing: false,
        error: null,
        tracks: lists[folder as string] ?? [],
      }),
    });
    chosen("/Old");
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    expect(await within(panel()).findByText("Old song")).toBeInTheDocument();

    // Another folder chosen in Settings.
    chosen("/New");
    expect(await within(panel()).findByText("New song")).toBeInTheDocument();
    expect(within(panel()).queryByText("Old song")).not.toBeInTheDocument();
    expect(calls.filter((c) => c.cmd === "cortina_folder").map((c) => c.args.folder)).toEqual([
      "/Old",
      "/New",
    ]);
  });

  it("reads the folder once for every slot, and again on Refresh", async () => {
    chosen("/Cortinas");
    let tracks = [folderTrack("First")];
    const { user, calls } = await setup(
      makeView({
        tandas: [makeTanda(["A"]), makeTanda(["B"]), makeTanda(["C"])],
        cortinas: [null, null],
      }),
      { cortina_folder: () => inFolder(tracks)() },
    );
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    expect(await within(panel()).findByText("First")).toBeInTheDocument();
    await user.click(screen.getByRole("group", { name: "Cortina 2" }));
    expect(within(panel()).getByText("First")).toBeInTheDocument();
    expect(calls.filter((c) => c.cmd === "cortina_folder")).toHaveLength(1);

    tracks = [folderTrack("First"), folderTrack("Added in Finder")];
    await user.click(within(panel()).getByRole("button", { name: "↻ Refresh" }));
    expect(await within(panel()).findByText("Added in Finder")).toBeInTheDocument();
    expect(calls.filter((c) => c.cmd === "cortina_folder")).toHaveLength(2);
  });

  it("never shows an older folder's files that arrive late", async () => {
    const answers: Record<string, (tracks: ReturnType<typeof folderTrack>[]) => void> = {};
    const { user } = await setup(milonga(), {
      cortina_folder: ({ folder }) =>
        new Promise((resolve) => {
          answers[folder as string] = (tracks) =>
            resolve({ folder, missing: false, error: null, tracks });
        }),
    });
    chosen("/Old");
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    chosen("/New");
    await act(async () => answers["/New"]([folderTrack("New song")]));
    await act(async () => answers["/Old"]([folderTrack("Old song")]));
    expect(within(panel()).getByText("New song")).toBeInTheDocument();
    expect(within(panel()).queryByText("Old song")).not.toBeInTheDocument();
  });

  it("marks the cortina already in the slot", async () => {
    chosen("/Cortinas");
    const inSlot = { ...folderTrack("Fly me to the moon"), path: "/music/Fly me to the moon.mp3" };
    const { user } = await setup(milonga(), { cortina_folder: inFolder([inSlot]) });
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    expect(
      await within(panel()).findByRole("button", { name: "Fly me to the moon is selected" }),
    ).toBeDisabled();
    expect(within(panel()).getByRole("listitem")).toHaveAttribute("aria-current", "true");
  });

  it("asks for a cortina folder when there's none", async () => {
    const { user, calls } = await setup(milonga());
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    expect(
      await within(panel()).findByText(/Choose a cortina folder in Settings/),
    ).toBeInTheDocument();
    expect(calls.filter((c) => c.cmd === "cortina_folder")).toEqual([]);
  });

  it.each([
    [
      { folder: "/Gone", missing: true, error: null, tracks: [] },
      "The cortina folder isn't there: /Gone",
    ],
    [{ folder: "/Empty", missing: false, error: null, tracks: [] }, "No audio files in /Empty."],
    [
      { folder: "/Locked", missing: false, error: "Operation not permitted", tracks: [] },
      "Can't read the cortina folder: Operation not permitted",
    ],
  ])("says when there's nothing to pick from (%#)", async (listing, text) => {
    chosen(listing.folder);
    const { user } = await setup(milonga(), { cortina_folder: () => listing });
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    expect(await within(panel()).findByText(text)).toBeInTheDocument();
  });

  it("says why the cortina folder couldn't be read", async () => {
    chosen("/Cortinas");
    const { user } = await setup(milonga(), {
      cortina_folder: () => Promise.reject("permission denied"),
    });
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    expect(await within(panel()).findByText("permission denied")).toBeInTheDocument();
  });

  it("is emptied by its × without being selected", async () => {
    const { user, calls } = await setup(milonga());
    await user.click(screen.getByRole("button", { name: "Remove cortina 1" }));
    expect(edits(calls)).toEqual([{ kind: "clearCortina", slot: 0 }]);
    expect(within(panel()).getByText(/Select a track/)).toBeInTheDocument();
  });
});
