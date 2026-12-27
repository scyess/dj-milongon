import { waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import type { PlayState } from "../ipc/bindings/PlayState";
import { initialPlayerState, usePlayerStore } from "../player/playerStore";
import { LOOK } from "../test/display";
import { done, fakeBackend, makeTanda, makeView } from "../test/milonga";
import { initialMilongaState, useMilongaStore } from "./milongaStore";
import type { Focus } from "../ipc/bindings/Focus";
import type { Selection } from "./selection";

/** What Rust last said about the main output. */
function playerIs(state: PlayState) {
  usePlayerStore.setState({
    playback: {
      state,
      fading: false,
      fadeMs: 3000,
      current: null,
      next: null,
      notice: null,
      behind: false,
    },
  });
}

describe("the milonga store", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    usePlayerStore.setState(initialPlayerState);
  });

  it("writes the metadata dialog's changes, showing the milonga as it is, or says why not", async () => {
    const written = makeView({ tandas: [makeTanda(["Gallo ciego"])] });
    let fail = false;
    fakeBackend({
      track_metadata_write: () => {
        if (fail) throw new Error("could not write the tags: the file is read-only");
        return written;
      },
    });
    const changes = [{ key: { kind: "standard" as const, name: "TrackTitle" }, values: ["X"] }];
    const { writeMetadata } = useMilongaStore.getState();
    expect(await writeMetadata("/music/Recuerdo.mp3", changes)).toBeNull();
    expect(useMilongaStore.getState().view).toEqual(written);
    expect(useMilongaStore.getState().notice).toBe("Written to the tags of “Recuerdo.mp3”.");

    fail = true;
    expect(await writeMetadata("/music/Recuerdo.mp3", changes)).toBe(
      "could not write the tags: the file is read-only",
    );
    // Said in the dialog, not the milonga's banner.
    expect(useMilongaStore.getState().error).toBeNull();
    expect(useMilongaStore.getState().busy).toBe(false);
  });

  it("keeps the selection on the item where Rust's answer has it, by its id", async () => {
    // Whatever Rust did: here a tanda arrived before the selected track's,
    // then a removal moved the track up. The page holds no rule for either.
    const [x, y, z] = [makeTanda(["X"]), makeTanda(["Y"]), makeTanda(["Z1", "Z2"])];
    fakeBackend({
      milonga_drop: () => ({
        view: makeView({ tandas: [x, y, z] }),
        added: 1,
        skipped: 0,
        unused: 0,
      }),
      milonga_edit: () => makeView({ tandas: [x, y, { ...z, tracks: [z.tracks[1]] }] }),
    });
    useMilongaStore.setState({
      view: makeView({ tandas: [x, z] }),
      selection: { kind: "track", at: { tanda: 1, index: 1 } },
    });
    const store = useMilongaStore.getState();
    await store.drop(["/m/Y.mp3"], { kind: "newTanda" });
    expect(useMilongaStore.getState().selection).toEqual({
      kind: "track",
      at: { tanda: 2, index: 1 },
    });
    await store.edit({ kind: "removeTrack", at: { tanda: 2, index: 0 } });
    expect(useMilongaStore.getState().selection).toEqual({
      kind: "track",
      at: { tanda: 2, index: 0 },
    });
  });

  it("says which edits a track moved into a cortina slot left behind", async () => {
    const tanda = makeTanda(["Recuerdo", "Bahía Blanca"]);
    tanda.tracks[1] = {
      ...tanda.tracks[1],
      overrides: { orchestra: "Di Sarli", genre: "Vals" },
    };
    const calls = fakeBackend({
      milonga_edit: () => makeView({ tandas: [makeTanda(["Recuerdo"])] }),
    });
    useMilongaStore.setState({ view: makeView({ tandas: [tanda, makeTanda(["Uno"])] }) });
    await useMilongaStore.getState().moveTrackToCortina({ tanda: 0, index: 1 }, 0);
    expect(calls.map((c) => c.args.edit)).toEqual([
      { kind: "moveTrackToCortina", from: { tanda: 0, index: 1 }, slot: 0 },
    ]);
    expect(useMilongaStore.getState().notice).toBe(
      "“Bahía Blanca” is now cortina 1. Its changes to Orchestra, Genre were left behind: a cortina shows as tagged.",
    );

    // No edits: nothing to say.
    useMilongaStore.setState({
      view: makeView({ tandas: [makeTanda(["A", "B"]), makeTanda(["C"])] }),
      notice: null,
    });
    await useMilongaStore.getState().moveTrackToCortina({ tanda: 0, index: 1 }, 0);
    expect(useMilongaStore.getState().notice).toBeNull();
  });

  it("renames a tanda by id in its turn: where it is then, and not if it's gone or another milonga opened", async () => {
    const [a, b] = [makeTanda(["A"]), makeTanda(["B"])];
    const calls = fakeBackend({
      milonga_view: () => makeView({ tandas: [a, b] }),
      // A move answered with the tandas swapped.
      milonga_edit: () => makeView({ tandas: [b, a] }),
    });
    await useMilongaStore.getState().load();
    const store = useMilongaStore.getState();
    const generation = store.generation;
    // Queued behind the move: it lands on B where B is by then.
    void store.edit({ kind: "moveTanda", from: 1, to: 0 });
    await store.renameTanda(b.id, "Bs", generation);
    expect(calls.filter((c) => c.cmd === "milonga_edit").map((c) => c.args.edit)).toEqual([
      { kind: "moveTanda", from: 1, to: 0 },
      { kind: "setTandaName", index: 0, name: "Bs" },
    ]);
    // A tanda no longer there, or a rename begun in another milonga: nothing.
    await store.renameTanda(999_999, "Gone", generation);
    await store.renameTanda(a.id, "Old", generation - 1);
    expect(calls.filter((c) => c.cmd === "milonga_edit")).toHaveLength(2);
  });

  it("brings the undone change on screen: its item selected, or the Milonga tab", async () => {
    const [a, b] = [makeTanda(["A"]), makeTanda(["B"])];
    let focus: Focus = { kind: "item", id: b.id, section: null };
    fakeBackend({
      milonga_view: () => makeView({ tandas: [a, b] }),
      milonga_undo: () => ({ view: makeView({ tandas: [a, b] }), action: "Edit Tanda", focus }),
    });
    await useMilongaStore.getState().load();
    const store = useMilongaStore.getState();
    store.select({ kind: "track", at: { tanda: 0, index: 0 } });
    store.openTab("milonga");
    await store.undo();
    let state = useMilongaStore.getState();
    expect(state.selection).toEqual({ kind: "tanda", index: 1 });
    expect(state.tab).toBeNull();
    expect(state.reveal).toEqual({ focus, n: 1 });

    focus = { kind: "milonga", section: "display" };
    await store.undo();
    state = useMilongaStore.getState();
    expect(state.selection, "kept").toEqual({ kind: "tanda", index: 1 });
    expect(state.tab).toBe("milonga");
    expect(state.reveal?.n).toBe(2);

    // Not while something is being dragged: the drag knows items by place.
    store.setDragging(true);
    await store.undo();
    await store.redo();
    expect(useMilongaStore.getState().reveal?.n).toBe(2);
    store.setDragging(false);

    // An addition undone: scrolled to, the selection left alone.
    focus = { kind: "place", id: a.id };
    await store.undo();
    expect(useMilongaStore.getState().selection).toEqual({ kind: "tanda", index: 1 });
  });

  it("keeps several rows selected when the change undone is among them", async () => {
    const [a, b] = [makeTanda(["A"]), makeTanda(["B"])];
    const view = makeView({ tandas: [a, b] });
    const focus: Focus = { kind: "item", id: b.tracks[0].id, section: null };
    fakeBackend({
      milonga_view: () => view,
      milonga_undo: () => ({ view, action: "Edit Tracks", focus }),
    });
    await useMilongaStore.getState().load();
    const rows: Selection = {
      kind: "rows",
      rows: [
        { kind: "track", at: { tanda: 0, index: 0 } },
        { kind: "track", at: { tanda: 1, index: 0 } },
      ],
    };
    useMilongaStore.setState({ selection: rows });
    await useMilongaStore.getState().undo();
    expect(useMilongaStore.getState().selection).toEqual(rows);
  });

  it("undoes and redoes, naming the change, and changes nothing when there's none", async () => {
    const [a, b] = [makeTanda(["A"]), makeTanda(["B"])];
    let action: string | null = "Remove Tanda";
    fakeBackend({
      milonga_view: () => makeView({ tandas: [a] }),
      milonga_undo: () => ({ view: makeView({ tandas: [a, b] }), action }),
      milonga_redo: () => ({ view: makeView({ tandas: [a] }), action }),
    });
    await useMilongaStore.getState().load();
    const store = useMilongaStore.getState();
    await store.undo();
    expect(useMilongaStore.getState().view?.tandas).toHaveLength(2);
    expect(useMilongaStore.getState().notice).toBe("Undone: Remove Tanda");
    await store.redo();
    expect(useMilongaStore.getState().view?.tandas).toHaveLength(1);
    expect(useMilongaStore.getState().notice).toBe("Redone: Remove Tanda");
    action = null;
    await store.undo();
    expect(useMilongaStore.getState().view?.tandas).toHaveLength(1);
    expect(useMilongaStore.getState().notice).toBe("Redone: Remove Tanda");
  });

  it("inserts a tanda above another by id in its turn, and not if it's gone", async () => {
    const [a, b] = [makeTanda(["A"]), makeTanda(["B"])];
    const calls = fakeBackend({
      milonga_view: () => makeView({ tandas: [a, b] }),
      milonga_edit: () => makeView({ tandas: [b, a] }),
    });
    await useMilongaStore.getState().load();
    const store = useMilongaStore.getState();
    // Queued behind the move: above B where B is by then.
    void store.edit({ kind: "moveTanda", from: 1, to: 0 });
    await store.insertTandaAbove(b.id);
    await store.insertTandaAbove(999_999);
    expect(calls.filter((c) => c.cmd === "milonga_edit").map((c) => c.args.edit)).toEqual([
      { kind: "moveTanda", from: 1, to: 0 },
      { kind: "insertTanda", index: 0 },
    ]);
  });

  it("opens the selection's own tab on every selection, and keeps the DJ's through edits", async () => {
    const tanda = makeTanda(["A"]);
    fakeBackend({ milonga_edit: () => makeView({ tandas: [tanda] }) });
    useMilongaStore.setState({ view: makeView({ tandas: [tanda] }) });
    const store = useMilongaStore.getState();
    const at = { kind: "track", at: { tanda: 0, index: 0 } } as const;
    store.select(at);
    expect(useMilongaStore.getState().tab).toBeNull();
    store.openTab("milonga");
    await store.edit({ kind: "setFadeMs", ms: 4000 });
    expect(useMilongaStore.getState().tab).toBe("milonga");
    // Selected again (the same row, another, or none): its own tab.
    store.select(at);
    expect(useMilongaStore.getState().tab).toBeNull();
    store.openTab("tanda");
    store.select(null);
    expect(useMilongaStore.getState().tab).toBeNull();
  });

  it("drops an edit made in a milonga that has since been replaced", async () => {
    const calls = fakeBackend({
      milonga_view: () => makeView(),
      milonga_open: () => done(makeView({ name: "Saturday", path: "/m/Saturday.milonga" })),
      milonga_edit: () => makeView({ name: "Saturday", dirty: true }),
    });
    const store = useMilongaStore.getState();
    await store.load();
    const first = useMilongaStore.getState().generation;

    const look = { ...LOOK, font: "Cinzel" };
    await Promise.all([
      store.open("/m/Saturday.milonga"),
      store.edit({ kind: "setDisplayLook", look }, first),
    ]);
    expect(useMilongaStore.getState().generation).toBe(first + 1);
    expect(calls.filter((c) => c.cmd === "milonga_edit")).toEqual([]);

    await store.edit({ kind: "setDisplayLook", look }, first + 1);
    expect(calls.filter((c) => c.cmd === "milonga_edit")).toHaveLength(1);
  });

  it("applies an edit made before Open to the milonga it was made in", async () => {
    const order: string[] = [];
    fakeBackend({
      milonga_view: () => makeView(),
      milonga_edit: () => {
        order.push("edit");
        return makeView({ dirty: false });
      },
      milonga_new: () => {
        order.push("new");
        return done(makeView());
      },
    });
    const store = useMilongaStore.getState();
    await store.load();
    const first = useMilongaStore.getState().generation;
    useMilongaStore.setState({ selection: { kind: "tanda", index: 0 }, notice: "Added 1 track" });

    await Promise.all([
      store.edit({ kind: "setDisplayLook", look: LOOK }, first),
      store.newMilonga(),
    ]);
    expect(order).toEqual(["edit", "new"]);
    const after = useMilongaStore.getState();
    expect(after.generation).toBe(first + 1);
    expect(after.selection).toBeNull();
    expect(after.notice).toBeNull();
  });
});

describe("New and Open while a milonga plays", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    usePlayerStore.setState(initialPlayerState);
  });

  const saturday = makeView({ name: "Saturday", path: "/m/Saturday.milonga" });

  /** A backend whose dialogs answer from `answers`, in order. */
  function backend(answers: string[], view = makeView()) {
    const calls = fakeBackend({
      milonga_view: () => view,
      milonga_new: () => done(makeView()),
      milonga_open: () => done(saturday),
      "plugin:dialog|open": () => "/m/Saturday.milonga",
      "plugin:dialog|message": () => answers.shift() ?? "unexpected question",
    });
    const questions = () =>
      calls
        .filter((c) => c.cmd === "plugin:dialog|message")
        .map((c) => (c.args as { message: string }).message);
    const sent = (cmd: string) => calls.filter((c) => c.cmd === cmd).map((c) => c.args);
    return { questions, sent };
  }

  it("asks before New, and stops playback on Yes", async () => {
    const { questions, sent } = backend(["Yes"]);
    await useMilongaStore.getState().load();
    playerIs("playing");
    await useMilongaStore.getState().newMilonga();
    expect(questions()).toEqual(["The current milonga is playing. Stop and create a new one?"]);
    expect(sent("milonga_new")).toEqual([{ stop: true }]);
  });

  it("asks before Open, and changes nothing on Cancel", async () => {
    const { questions, sent } = backend(["Cancel"]);
    await useMilongaStore.getState().load();
    playerIs("playing");
    await useMilongaStore.getState().open();
    expect(questions()).toEqual(["The current milonga is playing. Stop and open another one?"]);
    expect(sent("plugin:dialog|open")).toEqual([]);
    expect(sent("milonga_open")).toEqual([]);
  });

  it("asks before Open, and opens the picked file on Yes", async () => {
    const { questions, sent } = backend(["Yes"]);
    await useMilongaStore.getState().load();
    playerIs("playing");
    await useMilongaStore.getState().open();
    expect(questions()).toHaveLength(1);
    expect(sent("milonga_open")).toEqual([{ path: "/m/Saturday.milonga", stop: true }]);
    expect(useMilongaStore.getState().view?.name).toBe("Saturday");
  });

  it("asks for a dropped milonga file too", async () => {
    const { questions, sent } = backend(["Yes"]);
    await useMilongaStore.getState().load();
    playerIs("playing");
    await useMilongaStore.getState().drop(["/m/Saturday.milonga"], null);
    expect(questions()).toHaveLength(1);
    expect(sent("milonga_open")).toEqual([{ path: "/m/Saturday.milonga", stop: true }]);
  });

  it("then asks about unsaved changes, and Cancel there stops nothing", async () => {
    const { questions, sent } = backend(["Yes", "Cancel"], makeView({ dirty: true }));
    await useMilongaStore.getState().load();
    playerIs("playing");
    await useMilongaStore.getState().newMilonga();
    expect(questions()).toEqual([
      "The current milonga is playing. Stop and create a new one?",
      "Your changes to “Untitled milonga” haven't been saved and will be lost.",
    ]);
    expect(sent("milonga_new")).toEqual([]);
  });

  it("stops nothing if the Open dialog is cancelled", async () => {
    const calls = fakeBackend({
      milonga_view: () => makeView(),
      "plugin:dialog|message": () => "Yes",
      "plugin:dialog|open": () => null,
    });
    await useMilongaStore.getState().load();
    playerIs("playing");
    await useMilongaStore.getState().open();
    expect(calls.map((c) => c.cmd)).toEqual([
      "milonga_view",
      "plugin:dialog|message",
      "plugin:dialog|open",
    ]);
  });

  it("says nothing of an import the DJ called off: the music started meanwhile", async () => {
    const counts = { tracks: 2, tandas: 1, cortinas: 0, missing: 0, skipped: 0 };
    const calls = fakeBackend({
      milonga_view: () => saturday,
      "plugin:dialog|open": () => "/p/Friday.m3u8",
      // Rust found the music playing (the page thought it stopped).
      milonga_import: () => ({ replaced: { kind: "playing" }, counts }),
      "plugin:dialog|message": () => "Cancel",
    });
    await useMilongaStore.getState().load();
    await useMilongaStore.getState().importPlaylist();
    expect(calls.filter((c) => c.cmd === "milonga_import")).toHaveLength(1);
    expect(useMilongaStore.getState().view?.name).toBe("Saturday");
    expect(useMilongaStore.getState().notice).toBeNull();
  });

  it.each<PlayState>(["stopped", "paused"])("doesn't ask when %s", async (state) => {
    const { questions, sent } = backend([]);
    await useMilongaStore.getState().load();
    playerIs(state);
    await useMilongaStore.getState().newMilonga();
    await useMilongaStore.getState().open("/m/Saturday.milonga");
    expect(questions()).toEqual([]);
    expect(sent("milonga_new")).toEqual([{ stop: false }]);
    expect(sent("milonga_open")).toEqual([{ path: "/m/Saturday.milonga", stop: false }]);
  });

  it("never asks before Save or Save As", async () => {
    const calls = fakeBackend({
      milonga_view: () => saturday,
      milonga_save: () => saturday,
      "plugin:dialog|save": () => "/m/Sunday.milonga",
    });
    await useMilongaStore.getState().load();
    playerIs("playing");
    await useMilongaStore.getState().save();
    await useMilongaStore.getState().saveAs();
    expect(calls.map((c) => c.cmd)).toEqual([
      "milonga_view",
      "milonga_save",
      "plugin:dialog|save",
      "milonga_save",
    ]);
  });

  describe("when the player bar is a moment behind Rust", () => {
    /** Rust plays, though the player store still says paused (e.g. just after Resume). */
    function racing(answers: string[]) {
      const calls = fakeBackend({
        milonga_view: () => makeView(),
        milonga_new: ({ stop }) => (stop ? done(saturday) : { kind: "playing" }),
        "plugin:dialog|message": () => answers.shift() ?? "unexpected question",
      });
      const sent = () => calls.filter((c) => c.cmd === "milonga_new").map((c) => c.args);
      const asked = () => calls.filter((c) => c.cmd === "plugin:dialog|message").length;
      return { sent, asked };
    }

    it("asks once Rust says the music plays, and stops it on Yes", async () => {
      const { sent, asked } = racing(["Yes"]);
      await useMilongaStore.getState().load();
      playerIs("paused");
      await useMilongaStore.getState().newMilonga();
      expect(asked()).toBe(1);
      expect(sent()).toEqual([{ stop: false }, { stop: true }]);
      expect(useMilongaStore.getState().view?.name).toBe("Saturday");
    });

    it("keeps the milonga on Cancel", async () => {
      const { sent, asked } = racing(["Cancel"]);
      await useMilongaStore.getState().load();
      const before = useMilongaStore.getState().generation;
      playerIs("paused");
      await useMilongaStore.getState().newMilonga();
      expect(asked()).toBe(1);
      expect(sent()).toEqual([{ stop: false }]);
      expect(useMilongaStore.getState().generation).toBe(before);
      expect(useMilongaStore.getState().view?.name).toBe("Untitled milonga");
    });
  });

  it("keeps the milonga, and says why, if the other one fails to open after Yes", async () => {
    fakeBackend({
      milonga_view: () => makeView(),
      milonga_open: () => Promise.reject("not a valid milonga file"),
      "plugin:dialog|message": () => "Yes",
    });
    await useMilongaStore.getState().load();
    const before = useMilongaStore.getState().generation;
    playerIs("playing");
    await useMilongaStore.getState().open("/m/Broken.milonga");
    const after = useMilongaStore.getState();
    expect(after.error).toBe("not a valid milonga file");
    expect(after.generation).toBe(before);
    expect(after.view?.name).toBe("Untitled milonga");
  });

  describe("unsaved changes an earlier run left", () => {
    function backend(offer: { name: string } | null, answer: "Restore" | "Discard") {
      const recovered = makeView({ name: "Saturday", dirty: true });
      const calls = fakeBackend({
        milonga_view: () => makeView(),
        recovery_offer: () => offer,
        recovery_restore: () => done(recovered),
        recovery_discard: () => null,
        "plugin:dialog|message": () => answer,
      });
      const sent = (cmd: string) => calls.filter((c) => c.cmd === cmd).map((c) => c.args);
      const questions = () =>
        sent("plugin:dialog|message").map((args) => (args as { message: string }).message);
      return { sent, questions };
    }

    it("are offered back, and restored as unsaved changes", async () => {
      const { sent, questions } = backend({ name: "Saturday" }, "Restore");
      await useMilongaStore.getState().load();
      await useMilongaStore.getState().offerRecovery();
      expect(questions()).toEqual([
        "DJ Milongón closed without saving your changes to “Saturday”. Restore them?",
      ]);
      expect(sent("recovery_restore")).toEqual([{ stop: false }]);
      expect(useMilongaStore.getState().view?.name).toBe("Saturday");
      expect(useMilongaStore.getState().view?.dirty).toBe(true);
    });

    it("are removed if the DJ discards them", async () => {
      const { sent } = backend({ name: "Saturday" }, "Discard");
      await useMilongaStore.getState().load();
      await useMilongaStore.getState().offerRecovery();
      expect(sent("recovery_restore")).toEqual([]);
      expect(sent("recovery_discard")).toHaveLength(1);
      expect(useMilongaStore.getState().view?.name).toBe("Untitled milonga");
    });

    it("aren't asked about when there are none", async () => {
      const { sent, questions } = backend(null, "Restore");
      await useMilongaStore.getState().offerRecovery();
      expect(questions()).toEqual([]);
      expect(sent("recovery_discard")).toEqual([]);
    });
  });

  describe("closing the window", () => {
    it("with unsaved changes asks, and discarding them removes their copy", async () => {
      const calls = fakeBackend({
        milonga_view: () => makeView({ name: "Saturday", dirty: true }),
        recovery_clear: () => null,
        "plugin:dialog|message": () => "Discard Changes",
      });
      await useMilongaStore.getState().load();
      expect(await useMilongaStore.getState().confirmClose()).toBe(true);
      expect(calls.filter((c) => c.cmd === "recovery_clear")).toHaveLength(1);
    });

    it("saves the changes first when the DJ chooses to, then closes", async () => {
      const saturday = makeView({ name: "Saturday", path: "/m/Saturday.milonga", dirty: true });
      const calls = fakeBackend({
        milonga_view: () => saturday,
        milonga_save: () => ({ ...saturday, dirty: false }),
        recovery_clear: () => null,
        "plugin:dialog|message": () => "Save Milonga and Close",
      });
      await useMilongaStore.getState().load();
      expect(await useMilongaStore.getState().confirmClose()).toBe(true);
      expect(calls.map((c) => c.cmd)).toEqual(
        expect.arrayContaining(["milonga_save", "recovery_clear"]),
      );
    });

    it("stays open if saving fails, and says why", async () => {
      const saturday = makeView({ name: "Saturday", path: "/m/Saturday.milonga", dirty: true });
      fakeBackend({
        milonga_view: () => saturday,
        milonga_save: () => {
          throw new Error("The disk is full");
        },
        "plugin:dialog|message": () => "Save Milonga and Close",
      });
      await useMilongaStore.getState().load();
      expect(await useMilongaStore.getState().confirmClose()).toBe(false);
      expect(useMilongaStore.getState().error).toContain("The disk is full");
    });

    it("asks once for two close requests, after the edits already queued", async () => {
      const saturday = makeView({ name: "Saturday", path: "/m/Saturday.milonga", dirty: true });
      let answer: (label: string) => void = () => {};
      const calls = fakeBackend({
        milonga_view: () => saturday,
        milonga_edit: () => saturday,
        milonga_save: () => ({ ...saturday, dirty: false }),
        recovery_clear: () => null,
        "plugin:dialog|message": () => new Promise((resolve) => (answer = resolve)),
      });
      await useMilongaStore.getState().load();
      // An edit typed just before ⌘Q, then ⌘Q twice.
      const edited = useMilongaStore.getState().edit({ kind: "setFadeMs", ms: 4000 });
      const first = useMilongaStore.getState().confirmClose();
      const second = useMilongaStore.getState().confirmClose();
      await edited;
      await waitFor(() =>
        expect(calls.filter((c) => c.cmd === "plugin:dialog|message")).toHaveLength(1),
      );
      answer("Save Milonga and Close");
      expect(await first).toBe(true);
      expect(await second).toBe(true);
      const order = calls.map((c) => c.cmd);
      expect(order.indexOf("milonga_edit")).toBeLessThan(order.indexOf("milonga_save"));
      expect(order.filter((c) => c === "plugin:dialog|message")).toHaveLength(1);
    });

    it("cancelled keeps the changes and their copy", async () => {
      const calls = fakeBackend({
        milonga_view: () => makeView({ name: "Saturday", dirty: true }),
        "plugin:dialog|message": () => "Cancel",
      });
      await useMilongaStore.getState().load();
      expect(await useMilongaStore.getState().confirmClose()).toBe(false);
      expect(calls.filter((c) => c.cmd === "recovery_clear")).toEqual([]);
    });

    it("with nothing unsaved closes, removing any copy left", async () => {
      const calls = fakeBackend({
        milonga_view: () => makeView(),
        recovery_clear: () => null,
      });
      await useMilongaStore.getState().load();
      expect(await useMilongaStore.getState().confirmClose()).toBe(true);
      expect(calls.filter((c) => c.cmd === "recovery_clear")).toHaveLength(1);
    });
  });
});
