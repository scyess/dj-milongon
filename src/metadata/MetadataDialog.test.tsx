import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { TagChange } from "../ipc/bindings/TagChange";
import type { TrackMetadata } from "../ipc/bindings/TrackMetadata";
import { fakeBackend } from "../test/milonga";
import { TrackMetadataButton } from "./TrackMetadataButton";

const METADATA: TrackMetadata = {
  format: "MP3",
  durationMs: 185_000,
  bitrateKbps: 320,
  tags: [
    {
      key: { kind: "standard", name: "TrackTitle" },
      label: "Title",
      values: ["Recuerdo"],
      multiple: true,
      mapped: ["Title"],
    },
    {
      key: { kind: "standard", name: "TrackArtist" },
      label: "Artist",
      values: ["Osvaldo Pugliese"],
      multiple: true,
      mapped: ["Orchestra"],
    },
    {
      key: { kind: "standard", name: "TrackNumber" },
      label: "Track Number",
      values: [],
      multiple: false,
      mapped: [],
    },
    {
      key: { kind: "standard", name: "ContentGroup" },
      label: "Grouping",
      values: [],
      multiple: true,
      mapped: ["Singer", "Genre"],
    },
    {
      key: { kind: "custom", name: "SINGER" },
      label: "SINGER",
      values: ["Alberto Morán"],
      multiple: true,
      mapped: ["Singer"],
    },
  ],
};

function setup(
  answer = "Write",
  write: () => Promise<string | null> = async () => null,
  read: () => TrackMetadata = () => METADATA,
) {
  const user = userEvent.setup();
  const calls = fakeBackend({
    track_metadata: () => read(),
    // As Rust answers: SINGER the file's own; ÑO refused; any other new.
    track_metadata_custom: (args) => {
      const name = String(args.name).trim();
      if (name.toUpperCase() === "SINGER") return METADATA.tags[METADATA.tags.length - 1];
      if (name.includes("Ñ")) {
        throw new Error(
          `“${name}” can't name a custom tag in this file: its tags allow only plain letters, digits and punctuation`,
        );
      }
      return { key: { kind: "custom", name }, label: name, values: [], multiple: true, mapped: [] };
    },
    "plugin:dialog|message": () => answer,
  });
  const onWrite = vi.fn<(path: string, changes: TagChange[]) => Promise<string | null>>(write);
  render(<TrackMetadataButton path="/music/Recuerdo.mp3" onWrite={onWrite} />);
  return { user, calls, onWrite };
}

const dialog = () => within(screen.getByRole("dialog", { name: "Track Metadata" }));

describe("the metadata dialog", () => {
  it("shows every tag, the missing ones blank, and what the milonga reads from them", async () => {
    const { user, calls } = setup();
    await user.click(screen.getByRole("button", { name: "Track Metadata" }));
    expect(await dialog().findByLabelText("Title")).toHaveValue("Recuerdo");
    expect(calls.find((c) => c.cmd === "track_metadata")?.args).toEqual({
      path: "/music/Recuerdo.mp3",
    });
    expect(dialog().getByText("/music/Recuerdo.mp3")).toBeInTheDocument();
    expect(dialog().getByText("MP3 · 3:05 · 320 kbps")).toBeInTheDocument();
    expect(dialog().getByLabelText("Track Number")).toHaveValue("");
    expect(
      dialog().getByTitle(
        "This tag maps to the “Orchestra” field. (See the tag mapping in Settings.)",
      ),
    ).toHaveTextContent("🗺️");
    expect(dialog().getByLabelText("Grouping")).toHaveAccessibleDescription(
      "Maps to the “Singer” and “Genre” fields",
    );
    // A number holds one value: no "+".
    expect(dialog().getByRole("button", { name: "Add a value to Artist" })).toBeInTheDocument();
    expect(
      dialog().queryByRole("button", { name: "Add a value to Track Number" }),
    ).not.toBeInTheDocument();
    // Nothing changed: nothing to write.
    expect(
      dialog().getByRole("button", { name: "Write changes back to original file" }),
    ).toBeDisabled();
  });

  it("asks with the number of changes, writes them, and closes", async () => {
    const { user, calls, onWrite } = setup();
    await user.click(screen.getByRole("button", { name: "Track Metadata" }));
    const title = await dialog().findByLabelText("Title");
    await user.clear(title);
    await user.type(title, "Gallo ciego");
    await user.type(dialog().getByLabelText("Track Number"), "3");
    await user.click(dialog().getByRole("button", { name: "Add a value to SINGER" }));
    await user.type(dialog().getByLabelText("SINGER, value 2"), "Roberto Chanel");
    await user.click(dialog().getByRole("button", { name: "Write changes back to original file" }));

    const question = calls.find((c) => c.cmd === "plugin:dialog|message")?.args;
    expect(question?.message).toBe(
      "Write 3 changes into the tags of “Recuerdo.mp3”? This changes the audio file itself.",
    );
    await waitFor(() => expect(onWrite).toHaveBeenCalledOnce());
    expect(onWrite.mock.calls[0][0]).toBe("/music/Recuerdo.mp3");
    expect(onWrite.mock.calls[0][1]).toEqual([
      { key: { kind: "standard", name: "TrackTitle" }, values: ["Gallo ciego"] },
      { key: { kind: "standard", name: "TrackNumber" }, values: ["3"] },
      { key: { kind: "custom", name: "SINGER" }, values: ["Alberto Morán", "Roberto Chanel"] },
    ]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("writes nothing when the question is cancelled", async () => {
    const { user, onWrite } = setup("Cancel");
    await user.click(screen.getByRole("button", { name: "Track Metadata" }));
    await user.type(await dialog().findByLabelText("Track Number"), "3");
    const write = dialog().getByRole("button", { name: "Write changes back to original file" });
    await user.click(write);
    expect(onWrite).not.toHaveBeenCalled();
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("stays open, saying why, when the write fails", async () => {
    const { user, onWrite } = setup(
      "Write",
      async () => "could not write the tags: the file is read-only",
    );
    await user.click(screen.getByRole("button", { name: "Track Metadata" }));
    await user.type(await dialog().findByLabelText("Track Number"), "3");
    await user.click(dialog().getByRole("button", { name: "Write changes back to original file" }));
    expect(await dialog().findByRole("alert")).toHaveTextContent("read-only");
    expect(onWrite).toHaveBeenCalledOnce();
  });

  it('takes the focus into its first field, and into a line "+" adds', async () => {
    const { user } = setup();
    await user.click(screen.getByRole("button", { name: "Track Metadata" }));
    expect(await dialog().findByLabelText("Title")).toHaveFocus();
    await user.click(dialog().getByRole("button", { name: "Add a value to Artist" }));
    expect(dialog().getByLabelText("Artist, value 2")).toHaveFocus();
    // The 🗺️'s words are read with the field.
    expect(dialog().getByLabelText("Artist")).toHaveAccessibleDescription(
      "Maps to the “Orchestra” field",
    );
  });

  it("says why it couldn't read the file, with nothing to write", async () => {
    const { user } = setup(
      "Write",
      async () => null,
      () => {
        throw new Error("could not read file: the file is missing");
      },
    );
    await user.click(screen.getByRole("button", { name: "Track Metadata" }));
    expect(await dialog().findByRole("alert")).toHaveTextContent("the file is missing");
    expect(
      dialog().getByRole("button", { name: "Write changes back to original file" }),
    ).toBeDisabled();
  });

  it("stays open while writing, whatever is clicked or pressed", async () => {
    let finish: (failure: string | null) => void = () => {};
    const { user } = setup("Write", () => new Promise((resolve) => (finish = resolve)));
    await user.click(screen.getByRole("button", { name: "Track Metadata" }));
    await user.type(await dialog().findByLabelText("Track Number"), "3");
    await user.keyboard("{Enter}");
    await waitFor(() => expect(dialog().getByRole("button", { name: "Cancel" })).toBeDisabled());
    await user.keyboard("{Escape}");
    await user.click(document.querySelector(".modal-backdrop")!);
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    finish(null);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("adds a custom tag of the DJ's naming, blank, to write with a value", async () => {
    const { user, calls, onWrite } = setup();
    await user.click(screen.getByRole("button", { name: "Track Metadata" }));
    const name = await dialog().findByLabelText("Custom tag name");
    await user.type(name, "MOOD{Enter}");
    // Enter added it; it wrote nothing.
    expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(false);
    const mood = await dialog().findByLabelText("MOOD");
    expect(mood).toHaveValue("");
    expect(mood).toHaveFocus();
    expect(name).toHaveValue("");
    expect(
      dialog().getByRole("button", { name: "Write changes back to original file" }),
    ).toBeDisabled();
    // The same name again, before it's written: no second row.
    await user.type(name, "mood{Enter}");
    await waitFor(() => expect(mood).toHaveFocus());
    expect(dialog().getAllByLabelText("MOOD")).toHaveLength(1);
    await user.type(mood, "Melancholic");
    await user.click(dialog().getByRole("button", { name: "Write changes back to original file" }));
    await waitFor(() => expect(onWrite).toHaveBeenCalledOnce());
    expect(onWrite.mock.calls[0][1]).toEqual([
      { key: { kind: "custom", name: "MOOD" }, values: ["Melancholic"] },
    ]);
  });

  it("goes to the file's own tag for a name it has, and says why one can't be added", async () => {
    const { user } = setup();
    await user.click(screen.getByRole("button", { name: "Track Metadata" }));
    const name = await dialog().findByLabelText("Custom tag name");
    await user.type(name, "singer");
    await user.click(dialog().getByRole("button", { name: "Add Custom Tag" }));
    await waitFor(() => expect(dialog().getByLabelText("SINGER")).toHaveFocus());
    expect(dialog().getAllByLabelText("SINGER")).toHaveLength(1);

    await user.type(name, "AÑO{Enter}");
    expect(await dialog().findByRole("alert")).toHaveTextContent("plain letters");
    expect(name).toHaveValue("AÑO");
    expect(name).toHaveAccessibleDescription(expect.stringContaining("plain letters"));
    expect(dialog().getByRole("button", { name: "Add Custom Tag" })).toBeEnabled();
    // Typing again: the reason goes.
    await user.type(name, "S");
    expect(dialog().queryByRole("alert")).not.toBeInTheDocument();
  });

  it("never writes on Enter in the custom tag's name, even blank with changes pending", async () => {
    const { user, calls } = setup();
    await user.click(screen.getByRole("button", { name: "Track Metadata" }));
    await user.type(await dialog().findByLabelText("Track Number"), "3");
    await user.click(dialog().getByLabelText("Custom tag name"));
    await user.keyboard("{Enter}");
    expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(false);
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });
});
