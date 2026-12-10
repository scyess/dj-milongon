import { emit } from "@tauri-apps/api/event";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FoundTag } from "../ipc/bindings/FoundTag";
import type { TagField } from "../ipc/bindings/TagField";
import type { TagMapping } from "../ipc/bindings/TagMapping";
import type { TrackView } from "../ipc/bindings/TrackView";
import { fakeBackend, makeTrackView } from "../test/milonga";
import { DEFAULT_TAG_MAPPING, settingsHandlers } from "../test/settings";
import { initialPreferencesState, usePreferencesStore } from "./preferencesStore";
import { SettingsDialog } from "./SettingsDialog";
import { initialTagMappingState, useTagMappingStore } from "./tagMappingStore";
import { reorder } from "./TagMappingEditor";

type Handlers = Parameters<typeof fakeBackend>[0];

const TAGS: FoundTag[] = [
  { field: { kind: "title" }, value: "Recuerdo" },
  { field: { kind: "artist" }, value: "Osvaldo Pugliese" },
  { field: { kind: "grouping" }, value: "Traditional" },
  { field: { kind: "custom", name: "Cantor" }, value: "Alberto Morán" },
];

async function setup({
  handlers = {},
  file = null,
  tags = TAGS,
}: { handlers?: Handlers; file?: TrackView | null; tags?: FoundTag[] } = {}) {
  const user = userEvent.setup();
  const reread = vi.fn();
  const calls = fakeBackend({ ...settingsHandlers(undefined, undefined, tags), ...handlers });
  render(<SettingsDialog file={file} onTagsReread={reread} />);
  await act(() => emit("open-settings"));
  await screen.findByRole("group", { name: "Singer" });
  return { user, calls, reread };
}

const row = (field: string) => screen.getByRole("group", { name: field });
const chips = (field: string) =>
  within(row(field))
    .queryAllByRole("listitem")
    .map((item) => item.firstChild?.textContent);
const lastSent = (calls: { cmd: string; args: Record<string, unknown> }[]) =>
  sent(calls).slice(-1)[0];
const sent = (calls: { cmd: string; args: Record<string, unknown> }[]) =>
  calls.filter((c) => c.cmd === "tag_mapping_set").map((c) => c.args.mapping as TagMapping | null);

/**
 * jsdom lays nothing out, so dnd-kit would see every tag at one spot: give
 * each tag in a list its own place in a row, 100 px apart.
 */
function layOutTagsInRows() {
  return vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (
    this: Element,
  ) {
    const chip = this.closest(".tag-chip");
    const left = chip ? [...chip.parentElement!.children].indexOf(chip) * 100 : 0;
    return {
      x: left,
      y: 0,
      left,
      top: 0,
      right: left + 80,
      bottom: 20,
      width: 80,
      height: 20,
      toJSON: () => ({}),
    };
  });
}

async function moveWithKeys(
  user: ReturnType<typeof userEvent.setup>,
  handle: string,
  keys: string,
) {
  screen.getByRole("button", { name: handle }).focus();
  await user.keyboard(`[Space]${keys}`);
  // dnd-kit moves on the next animation frame.
  await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
  await user.keyboard("[Space]");
}

describe("the tag mapping in Settings", () => {
  beforeEach(() => {
    layOutTagsInRows();
    usePreferencesStore.setState(initialPreferencesState);
    useTagMappingStore.setState(initialTagMappingState);
  });

  it("lists each field's tags in the order they're read", async () => {
    await setup();
    expect(chips("Title")).toEqual(["Title"]);
    expect(chips("Orchestra")).toEqual(["Artist", "Album Artist"]);
    expect(chips("Singer")).toEqual(["SINGER", "VOCALIST", "Grouping"]);
    expect(chips("Year")).toEqual(["Date"]);
  });

  it("adds, reorders and removes tags, and Rust reads the files again each time", async () => {
    const { user, calls, reread } = await setup();
    const orchestra = within(row("Orchestra"));
    await user.selectOptions(
      orchestra.getByRole("combobox", { name: "Add a tag to Orchestra" }),
      "Composer",
    );
    expect(chips("Orchestra")).toEqual(["Artist", "Album Artist", "Composer"]);
    // A tag already listed can't be added again.
    expect(orchestra.queryByRole("option", { name: "Artist" })).not.toBeInTheDocument();

    // Moved with the keyboard: Space picks it up, arrows move it, Space drops it.
    await moveWithKeys(user, "Composer, for Orchestra", "{ArrowLeft}");
    expect(chips("Orchestra")).toEqual(["Artist", "Composer", "Album Artist"]);
    await moveWithKeys(user, "Artist, for Orchestra", "{ArrowRight}");
    expect(chips("Orchestra")).toEqual(["Composer", "Artist", "Album Artist"]);

    await user.click(within(row("Title")).getByRole("button", { name: "Remove Title from Title" }));
    expect(within(row("Title")).getByText("The file's name")).toBeInTheDocument();
    // The focus goes to the row's "Add…", not the page.
    expect(
      within(row("Title")).getByRole("combobox", { name: "Add a tag to Title" }),
    ).toHaveFocus();

    await waitFor(() => expect(reread).toHaveBeenCalled());
    const last = lastSent(calls);
    expect(last?.orchestra).toEqual([
      { kind: "composer" },
      { kind: "artist" },
      { kind: "albumArtist" },
    ]);
    expect(last?.title).toEqual([]);
    expect(last?.singer).toEqual(DEFAULT_TAG_MAPPING.singer);
  });

  it("adds a custom tag by name; Escape closes the name, not the window", async () => {
    const { user, calls } = await setup();
    const singer = within(row("Singer"));
    const add = () => singer.getByRole("combobox", { name: "Add a tag to Singer" });
    await user.selectOptions(add(), "Custom tag…");
    const name = singer.getByRole("textbox", { name: "Custom tag name for Singer" });
    expect(name).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: "Settings" })).toBeInTheDocument();
    expect(singer.queryByRole("textbox")).not.toBeInTheDocument();

    await user.selectOptions(add(), "Custom tag…");
    // The same name as one listed (any case) can't be added.
    await user.type(singer.getByRole("textbox"), "singer");
    expect(singer.getByRole("button", { name: "Add" })).toBeDisabled();
    await user.clear(singer.getByRole("textbox"));
    await user.type(singer.getByRole("textbox"), " Cantor {Enter}");
    expect(chips("Singer")).toEqual(["SINGER", "VOCALIST", "Grouping", "Cantor"]);
    await waitFor(() =>
      expect(lastSent(calls)?.singer.slice(-1)[0]).toEqual({ kind: "custom", name: "Cantor" }),
    );

    await user.selectOptions(add(), "Custom tag…");
    await user.type(singer.getByRole("textbox"), "Voz");
    await user.click(singer.getByRole("button", { name: "Add" }));
    expect(chips("Singer")).toContain("Voz");
    await user.selectOptions(add(), "Custom tag…");
    await user.click(singer.getByRole("button", { name: "Cancel" }));
    expect(singer.queryByRole("textbox")).not.toBeInTheDocument();
  });

  it("cancels a keyboard move with Escape, leaving the window open", async () => {
    const { user, calls } = await setup();
    screen.getByRole("button", { name: "VOCALIST, for Singer" }).focus();
    await user.keyboard("[Space]");
    expect(screen.getByRole("button", { name: "VOCALIST, for Singer" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    await user.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: "Settings" })).toBeInTheDocument();
    expect(chips("Singer")).toEqual(["SINGER", "VOCALIST", "Grouping"]);
    expect(sent(calls)).toEqual([]);
    // Not dragging now: Escape closes the window.
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("resets to Rust's defaults", async () => {
    const { user, calls, reread } = await setup();
    await user.click(
      within(row("Singer")).getByRole("button", { name: "Remove Grouping from Singer" }),
    );
    expect(chips("Singer")).toEqual(["SINGER", "VOCALIST"]);
    await user.click(screen.getByRole("button", { name: "Reset tag mapping" }));
    await waitFor(() => expect(chips("Singer")).toEqual(["SINGER", "VOCALIST", "Grouping"]));
    expect(lastSent(calls)).toBeNull();
    expect(reread).toHaveBeenCalled();
  });

  it("keeps the last of two quick changes, and rereads once", async () => {
    const answers: (() => void)[] = [];
    const { user, reread } = await setup({
      handlers: {
        tag_mapping_set: (args) =>
          new Promise((resolve) => answers.push(() => resolve(args.mapping))),
      },
    });
    const singer = within(row("Singer"));
    await user.click(singer.getByRole("button", { name: "Remove Grouping from Singer" }));
    await user.click(singer.getByRole("button", { name: "Remove VOCALIST from Singer" }));
    expect(chips("Singer")).toEqual(["SINGER"]);
    await waitFor(() => expect(answers).toHaveLength(1));
    await act(async () => answers[0]());
    // The first answer is out of date: the screen keeps the second change.
    expect(chips("Singer")).toEqual(["SINGER"]);
    expect(reread).not.toHaveBeenCalled();
    await waitFor(() => expect(answers).toHaveLength(2));
    await act(async () => answers[1]());
    expect(reread).toHaveBeenCalledTimes(1);
  });

  it("says why a change failed, and shows what Rust has", async () => {
    const { user, reread } = await setup({
      handlers: {
        tag_mapping_set: () => {
          throw new Error("disk full");
        },
      },
    });
    await user.click(
      within(row("Singer")).getByRole("button", { name: "Remove Grouping from Singer" }),
    );
    expect(await screen.findByText("disk full")).toBeInTheDocument();
    expect(chips("Singer")).toEqual(["SINGER", "VOCALIST", "Grouping"]);
    expect(reread).toHaveBeenCalled();
  });

  it("says why the mapping couldn't be read", async () => {
    const user = userEvent.setup();
    fakeBackend({
      ...settingsHandlers(),
      tag_mapping: () => {
        throw new Error("no settings");
      },
    });
    render(<SettingsDialog />);
    await act(() => emit("open-settings"));
    expect(await screen.findByText("no settings")).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Singer" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Done" }));
  });
});

describe("the selected track's tags in Settings", () => {
  beforeEach(() => {
    usePreferencesStore.setState(initialPreferencesState);
    useTagMappingStore.setState(initialTagMappingState);
  });

  const table = () => screen.findByRole("table", { name: "Tags in “Recuerdo”" });

  it("asks for a track when none is selected", async () => {
    await setup();
    expect(screen.getByText(/Select a track in the milonga/)).toBeInTheDocument();
  });

  it("lists the file's tags and which fields read them", async () => {
    const { calls } = await setup({ file: makeTrackView() });
    const rows = within(await table())
      .getAllByRole("row")
      .slice(1);
    const text = rows.map((r) =>
      [...r.querySelectorAll("th, td")].map((c) => c.firstChild?.textContent),
    );
    expect(text).toEqual([
      ["Title", "Recuerdo", "Title"],
      ["Artist", "Osvaldo Pugliese", "Orchestra"],
      ["Grouping", "Traditional", "Singer"],
      ["Cantor", "Alberto Morán", ""],
    ]);
    expect(calls.find((c) => c.cmd === "track_tags")?.args).toEqual({
      path: "/music/Recuerdo.mp3",
    });
  });

  it("adds a tag it lists to a field", async () => {
    const { user, calls, reread } = await setup({ file: makeTrackView() });
    await table();
    await user.selectOptions(screen.getByRole("combobox", { name: "Read Cantor for…" }), "Singer");
    expect(chips("Singer")).toEqual(["SINGER", "VOCALIST", "Grouping", "Cantor"]);
    await waitFor(() => expect(reread).toHaveBeenCalled());
    expect(lastSent(calls)?.singer.slice(-1)[0]).toEqual({ kind: "custom", name: "Cantor" });
  });

  it("says when the file has no tags", async () => {
    await setup({ file: makeTrackView(), tags: [] });
    expect(await screen.findByText("The file has no tags.")).toBeInTheDocument();
  });

  it("says when the file is missing", async () => {
    const { calls } = await setup({ file: makeTrackView({}, true) });
    expect(
      screen.getByText("“Recuerdo” is missing, so it has no tags to show."),
    ).toBeInTheDocument();
    expect(calls.some((c) => c.cmd === "track_tags")).toBe(false);
  });

  it("says why the tags couldn't be read", async () => {
    await setup({
      file: makeTrackView(),
      handlers: {
        track_tags: () => {
          throw new Error("not a recognized audio file");
        },
      },
    });
    expect(
      await screen.findByText("Can't read its tags: not a recognized audio file"),
    ).toBeInTheDocument();
  });
});

describe("reorder", () => {
  const tags: TagField[] = [
    { kind: "artist" },
    { kind: "custom", name: "SINGER" },
    { kind: "grouping" },
  ];

  it("moves a tag to where it was dropped", () => {
    expect(reorder(tags, "grouping", "artist")).toEqual([tags[2], tags[0], tags[1]]);
    expect(reorder(tags, "artist", "custom:singer")).toEqual([tags[1], tags[0], tags[2]]);
  });

  it("changes nothing for a drop on itself, outside, or of an unknown tag", () => {
    expect(reorder(tags, "artist", "artist")).toBe(tags);
    expect(reorder(tags, "artist", null)).toBe(tags);
    expect(reorder(tags, "composer", "artist")).toBe(tags);
  });
});
