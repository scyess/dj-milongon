import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { TrackOverrides } from "../ipc/bindings/TrackOverrides";
import { createFakeDrop, fakeBackend, makeTanda, makeTrackView, makeView } from "../test/milonga";
import { MilongaPane } from "./MilongaPane";
import { initialMilongaState, useMilongaStore } from "./milongaStore";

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

describe("year and style", () => {
  beforeEach(() => useMilongaStore.setState(initialMilongaState));

  it("hides a wrong year, which can then be written to the file", async () => {
    const hidden = milonga({ year: "" });
    const { user, calls } = await setup(milonga(), { milonga_edit: () => hidden });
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
    expect(
      within(panel()).getByRole("button", { name: "Remove from milonga" }),
    ).toBeInTheDocument();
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
    const written = milonga();
    const { user, calls } = await setup(milonga({ singer: "Roberto Chanel" }), {
      "plugin:dialog|message": () => "Write",
      milonga_write_tags: () => written,
    });
    const details = await selectTrack(user, "La yumba");

    await user.click(details.getByRole("button", { name: "Write changes back to original file" }));

    expect(await screen.findByText("Written to the tags of “La yumba.mp3”.")).toBeInTheDocument();
    const write = calls.find((c) => c.cmd === "milonga_write_tags");
    expect(write?.args).toEqual({ at: { tanda: 0, index: 1 } });
    const question = calls.find((c) => c.cmd === "plugin:dialog|message");
    expect(String(question?.args.message)).toContain("1 change");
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

  it("empties a cortina slot", async () => {
    const { user, calls } = await setup(milonga());

    await user.click(screen.getByRole("button", { name: "Remove cortina 1" }));

    await waitFor(() => expect(edits(calls)).toEqual([{ kind: "clearCortina", slot: 0 }]));
  });

  it("removes the selected track with its panel button", async () => {
    const { user, calls } = await setup(milonga());
    const details = await selectTrack(user, "La yumba");
    await user.click(details.getByRole("button", { name: "Remove from milonga" }));
    await waitFor(() =>
      expect(edits(calls)).toEqual([{ kind: "removeTrack", at: { tanda: 0, index: 1 } }]),
    );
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

describe("milonga settings", () => {
  beforeEach(() => useMilongaStore.setState(initialMilongaState));

  const settings = () => within(screen.getByRole("region", { name: "Milonga settings" }));

  it("chooses how much silence goes between tracks", async () => {
    const { user, calls } = await setup(milonga());
    expect(settings().getByLabelText("Between tracks of a tanda")).toHaveValue("none");
    await user.selectOptions(settings().getByLabelText("Between tracks of a tanda"), "Fixed gap");
    expect(edits(calls)).toEqual([{ kind: "setTrackGap", gap: { mode: "fixed", ms: 2000 } }]);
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

  it("overrides the fade time, and typing the default back removes the override", async () => {
    // A backend that keeps the fade time, as Rust does.
    let current = milonga();
    const { user, calls } = await setup(current, {
      milonga_edit: (args) => {
        current = { ...current, fadeMs: (args.edit as { ms: number | null }).ms };
        return current;
      },
    });
    // Looked up each time: the field is re-created when the value changes.
    const fade = () => settings().getByLabelText("Cortina fade (seconds)");
    expect(fade()).toHaveValue(3);
    await user.clear(fade());
    await user.type(fade(), "5{Enter}");
    await waitFor(() => expect(fade()).toHaveValue(5));
    await user.clear(fade());
    await user.type(fade(), "3{Enter}");
    expect(edits(calls)).toEqual([
      { kind: "setFadeMs", ms: 5000 },
      { kind: "setFadeMs", ms: null },
    ]);
  });

  it("resets an overridden fade time", async () => {
    const { user, calls } = await setup({ ...milonga(), fadeMs: 5000 });
    expect(settings().getByLabelText("Cortina fade (seconds)")).toHaveValue(5);
    await user.click(settings().getByRole("button", { name: "Reset Cortina fade (seconds)" }));
    expect(edits(calls)).toEqual([{ kind: "setFadeMs", ms: null }]);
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
  beforeEach(() => useMilongaStore.setState(initialMilongaState));

  it("shows its title and artist, read-only", async () => {
    const { user } = await setup(milonga());
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    const details = within(panel());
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

  it("is emptied by its × without being selected", async () => {
    const { user, calls } = await setup(milonga());
    await user.click(screen.getByRole("button", { name: "Remove cortina 1" }));
    expect(edits(calls)).toEqual([{ kind: "clearCortina", slot: 0 }]);
    expect(within(panel()).getByText(/Select a track/)).toBeInTheDocument();
  });
});
