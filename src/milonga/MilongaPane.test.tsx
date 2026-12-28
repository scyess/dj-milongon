import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import { fileNameFor } from "../ipc/milonga";
import {
  aimAt,
  createFakeDrop,
  done,
  fakeBackend,
  makeDropResult,
  makeTanda,
  makeTrackView,
  makeView,
} from "../test/milonga";
import { OWN_DROP_ATTRIBUTE } from "../shared/ownArea";
import { pageDrag } from "../shared/pageDrag";
import { MilongaPane } from "./MilongaPane";
import { initialMilongaState, MISSED_DROP, useMilongaStore } from "./milongaStore";
import { initialFoldState, useFoldStore } from "./foldStore";
import { useHighlightStore } from "./highlightStore";

// vi.mock is hoisted above the imports, so the fake must be created with vi.hoisted.
const fakeDrop = vi.hoisted(() => ({ current: null as ReturnType<typeof createFakeDrop> | null }));
vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    fakeDrop.current!.onFileDrop(...args),
}));

const twoTandas = makeView({
  dirty: true,
  tandas: [
    makeTanda(["Recuerdo", "La yumba"]),
    makeTanda(["Bahía Blanca"], { orchestra: "Carlos Di Sarli" }),
  ],
});

/** Renders the pane over a backend whose milonga starts as `view`, and waits until it's ready. */
async function renderPane(
  view: MilongaView,
  handlers: Record<string, (args: Record<string, unknown>) => unknown> = {},
) {
  const calls = fakeBackend({ milonga_view: () => view, ...handlers });
  render(<MilongaPane />);
  await waitFor(() => expect(fakeDrop.current!.onFileDrop).toHaveBeenCalled());
  await screen.findByRole("heading", { name: new RegExp(view.name) });
  await waitFor(() => expect(useMilongaStore.getState().busy).toBe(false));
  return calls;
}

/** The milonga's status line (dnd-kit adds its own role="status" announcer). */
const milongaStatus = () => screen.getByRole("status", { name: "Milonga status" });

const called = (calls: ReturnType<typeof fakeBackend>, cmd: string) =>
  calls.filter((c) => c.cmd === cmd);

describe("MilongaPane", () => {
  beforeEach(() => {
    fakeDrop.current = createFakeDrop();
    // The store is a module-level singleton; reset it so tests don't leak state.
    useMilongaStore.setState(initialMilongaState);
    useFoldStore.setState(initialFoldState);
    useHighlightStore.setState({ on: false });
  });

  describe("showing the milonga", () => {
    it("invites the DJ to drag tracks into an empty milonga", async () => {
      await renderPane(makeView());
      expect(screen.getByRole("heading", { name: "Untitled milonga" })).toBeInTheDocument();
      expect(screen.getByText(/Drag tracks or folders from Finder here/)).toBeInTheDocument();
      expect(milongaStatus()).toHaveTextContent(/^0 tandas, 0 tracks$/);
    });

    it("shows each tanda's derived header and its tracks in order", async () => {
      await renderPane(twoTandas);
      const first = screen.getByRole("region", { name: "Tanda 1" });
      expect(
        within(first).getByText("Osvaldo Pugliese · Alberto Morán · 1944 · Tango · Traditional"),
      ).toBeInTheDocument();
      const [, ...rows] = within(first).getAllByRole("row");
      expect(rows.map((r) => within(r).getAllByRole("cell")[1].textContent)).toEqual([
        "Recuerdo",
        "La yumba",
      ]);
      expect(milongaStatus()).toHaveTextContent("2 tandas, 3 tracks");
    });

    it("shows how long each tanda and the whole milonga last", async () => {
      // Rust adds the gaps; here each track lasts 3:01, with no gap.
      await renderPane(twoTandas);
      const header = (name: string) =>
        screen.getByRole("region", { name }).querySelector(".tanda-time")!;
      expect(header("Tanda 1")).toHaveTextContent(/^6:02$/);
      expect(header("Tanda 2")).toHaveTextContent(/^3:01$/);
      expect(milongaStatus()).toHaveTextContent("2 tandas, 3 tracks, 9:03 (without cortinas)");
    });

    it("says when the time counts the cortinas, as they fade by themselves", async () => {
      await renderPane({
        ...twoTandas,
        timeCountsCortinas: true,
        time: { ms: 587_000, unknown: 0 },
      });
      expect(milongaStatus()).toHaveTextContent(
        "2 tandas, 3 tracks, 9:47 (with auto cortina fades)",
      );
    });

    it("tints what needs work while Highlight Incomplete is on", async () => {
      const user = userEvent.setup();
      const four = makeTanda(["A", "B", "C", "D"]);
      const two = makeTanda(["E", "F"]);
      await renderPane(makeView({ tandas: [four, two, makeTanda(["G", "H", "I"])] }));
      const tanda = (name: string) => screen.getByRole("region", { name });
      const slots = () => [...document.querySelectorAll(".cortina-slot")];
      const toggle = screen.getByRole("button", { name: "Highlight Incomplete" });
      expect(toggle).toHaveAttribute("aria-pressed", "false");
      expect(document.querySelector(".incomplete")).toBeNull();

      await user.click(toggle);
      expect(toggle).toHaveAttribute("aria-pressed", "true");
      expect(tanda("Tanda 1")).not.toHaveClass("incomplete");
      expect(tanda("Tanda 2")).toHaveClass("incomplete");
      expect(tanda("Tanda 2")).toHaveAttribute("aria-description", "Incomplete");
      // Both slots are empty.
      expect(slots().every((slot) => slot.classList.contains("incomplete"))).toBe(true);

      await user.click(toggle);
      expect(document.querySelector(".incomplete")).toBeNull();
    });

    it("marks times that leave out tracks of unknown length", async () => {
      const tanda = { ...makeTanda(["Recuerdo", "Gone"]), time: { ms: 181_000, unknown: 1 } };
      await renderPane(makeView({ tandas: [tanda] }));
      const note = "Not counting 1 track of unknown length";
      const time = screen.getByRole("region", { name: "Tanda 1" }).querySelector(".tanda-time")!;
      // "+" for the eye (with the note on hover), the note itself for screen readers.
      expect(time).toHaveTextContent(`3:01+ (${note})`);
      expect(time).toHaveAttribute("title", note);
      expect(milongaStatus()).toHaveTextContent(
        `1 tanda, 2 tracks, 3:01+ (without cortinas) (${note})`,
      );
      // In full on hover: it's cut short when the side panel is narrow.
      expect(milongaStatus()).toHaveAttribute(
        "title",
        `1 tanda, 2 tracks, 3:01+ (without cortinas). ${note}`,
      );
    });

    it("shows no time for empty tandas, nor a note when every length is known", async () => {
      await renderPane(makeView({ tandas: [makeTanda([])] }));
      expect(
        screen.getByRole("region", { name: "Tanda 1" }).querySelector(".tanda-time"),
      ).toBeNull();
      expect(milongaStatus()).toHaveTextContent(/^1 tanda, 0 tracks$/);

      await act(() => useMilongaStore.setState({ view: twoTandas }));
      expect(milongaStatus()).toHaveAttribute(
        "title",
        "2 tandas, 3 tracks, 9:03 (without cortinas)",
      );
      expect(
        screen.getByRole("region", { name: "Tanda 1" }).querySelector(".tanda-time"),
      ).toHaveTextContent(/^6:02$/);
    });

    it("leaves out header fields that are empty", async () => {
      await renderPane(
        makeView({ tandas: [makeTanda(["Recuerdo"], { singer: null, style: null })] }),
      );
      expect(screen.getByText("Osvaldo Pugliese · 1944 · Tango")).toBeInTheDocument();
    });

    it("shows an empty cortina slot as a placeholder between tandas", async () => {
      await renderPane(twoTandas);
      const slot = screen.getByRole("group", { name: "Cortina 1" });
      expect(slot).toHaveTextContent("Empty: drop a file or a track here");
      expect(screen.queryByRole("group", { name: "Cortina 2" })).not.toBeInTheDocument();
    });

    it("shows a filled cortina slot", async () => {
      await renderPane({
        ...twoTandas,
        cortinas: [
          makeTrackView({
            title: "Fly me to the moon",
            orchestra: "Frank Sinatra",
            durationMs: 45_000,
          }),
        ],
      });
      const slot = screen.getByRole("group", { name: "Cortina 1" });
      expect(slot).toHaveTextContent("Fly me to the moon — Frank Sinatra");
      expect(slot).toHaveTextContent("0:45");
    });

    it("flags tracks whose files are missing", async () => {
      const tanda = makeTanda([]);
      tanda.tracks = [makeTrackView({ title: "Gone", path: "/music/Gone.mp3" }, true)];
      await renderPane(makeView({ tandas: [tanda] }));
      const row = screen.getByText("Gone").closest("tr")!;
      expect(row).toHaveClass("track-missing");
      expect(row).toHaveAttribute("title", "File not found: /music/Gone.mp3");
      expect(within(row).getByText("missing")).toBeInTheDocument();
    });

    it("marks unsaved changes", async () => {
      await renderPane(twoTandas);
      expect(
        screen.getByRole("heading", { name: "Untitled milonga, unsaved changes" }),
      ).toBeInTheDocument();
    });
  });

  describe("dropping from Finder", () => {
    it("starts a new tanda when dropped outside any tanda", async () => {
      const after = makeView({ dirty: true, tandas: [makeTanda(["Recuerdo"])] });
      const calls = await renderPane(makeView(), { milonga_drop: () => makeDropResult(after) });
      aimAt(screen.getByText(/Drag tracks or folders/));

      act(() => fakeDrop.current!.drop(["/music/Pugliese"]));

      expect(await screen.findByRole("region", { name: "Tanda 1" })).toBeInTheDocument();
      expect(called(calls, "milonga_drop")[0].args).toEqual({
        paths: ["/music/Pugliese"],
        target: { kind: "newTanda" },
      });
    });

    it("adds to the tanda it's dropped on", async () => {
      const calls = await renderPane(twoTandas, { milonga_drop: () => makeDropResult(twoTandas) });
      aimAt(within(screen.getByRole("region", { name: "Tanda 2" })).getByText("Bahía Blanca"));

      act(() => fakeDrop.current!.drop(["/music/a.mp3"]));

      await waitFor(() => expect(called(calls, "milonga_drop")).toHaveLength(1));
      expect(called(calls, "milonga_drop")[0].args.target).toEqual({ kind: "tanda", index: 1 });
    });

    it("opens a folded tanda it's dropped on", async () => {
      const calls = await renderPane(twoTandas, { milonga_drop: () => makeDropResult(twoTandas) });
      const user = userEvent.setup();
      await user.click(screen.getByRole("button", { name: "Tanda 2 tracks" }));
      expect(screen.queryByRole("table", { name: "Tanda 2 tracks" })).not.toBeInTheDocument();
      aimAt(within(screen.getByRole("region", { name: "Tanda 2" })).getByText("1 track"));

      act(() => fakeDrop.current!.drop(["/music/a.mp3"]));

      await waitFor(() => expect(called(calls, "milonga_drop")).toHaveLength(1));
      expect(await screen.findByRole("table", { name: "Tanda 2 tracks" })).toBeInTheDocument();
    });

    it("leaves a folded tanda folded when what's dropped on it isn't its tracks", async () => {
      // A saved tanda from the library's window: Rust makes it a new tanda.
      const calls = await renderPane(twoTandas, {
        milonga_drop: () => makeDropResult(twoTandas, { added: 2 }),
      });
      const user = userEvent.setup();
      await user.click(screen.getByRole("button", { name: "Tanda 2 tracks" }));
      aimAt(within(screen.getByRole("region", { name: "Tanda 2" })).getByText("1 track"));

      act(() => fakeDrop.current!.drop(["/data/dragged tandas/Di Sarli.savedtanda"]));

      await waitFor(() => expect(called(calls, "milonga_drop")).toHaveLength(1));
      await waitFor(() => expect(useMilongaStore.getState().busy).toBe(false));
      expect(screen.queryByRole("table", { name: "Tanda 2 tracks" })).not.toBeInTheDocument();
    });

    it("fills the cortina slot it's dropped on", async () => {
      const calls = await renderPane(twoTandas, { milonga_drop: () => makeDropResult(twoTandas) });
      aimAt(screen.getByRole("group", { name: "Cortina 1" }));

      act(() => fakeDrop.current!.drop(["/music/cortina.mp3"]));

      await waitFor(() => expect(called(calls, "milonga_drop")).toHaveLength(1));
      expect(called(calls, "milonga_drop")[0].args.target).toEqual({ kind: "cortina", slot: 0 });
    });

    it("highlights the target under the cursor while dragging", async () => {
      await renderPane(twoTandas);
      const tanda = screen.getByRole("region", { name: "Tanda 2" });
      aimAt(tanda);

      act(() => fakeDrop.current!.over());
      expect(tanda).toHaveClass("drop-hover");
      expect(screen.getByRole("region", { name: "Tanda 1" })).not.toHaveClass("drop-hover");

      act(() => fakeDrop.current!.leave());
      expect(tanda).not.toHaveClass("drop-hover");
    });

    it("ignores a drop that misses every target, and says where to drop", async () => {
      const calls = await renderPane(twoTandas);
      // The milonga's name, in the toolbar: not a place to drop.
      aimAt(screen.getByRole("heading", { name: new RegExp(twoTandas.name) }));

      act(() => fakeDrop.current!.drop(["/music/a.mp3"]));

      expect(await screen.findByText(MISSED_DROP)).toBeInTheDocument();
      expect(called(calls, "milonga_drop")).toHaveLength(0);
    });

    it("takes tracks dragged from the library as it takes files from Finder", async () => {
      const calls = await renderPane(twoTandas, { milonga_drop: () => makeDropResult(twoTandas) });
      const tanda = screen.getByRole("region", { name: "Tanda 2" });
      aimAt(tanda);
      act(() => pageDrag.over({ x: 10, y: 10 }));
      expect(tanda).toHaveClass("drop-hover");
      // Cancelled (Escape, out of the window): nothing lit, nothing dropped.
      act(() => pageDrag.leave());
      expect(tanda).not.toHaveClass("drop-hover");
      expect(called(calls, "milonga_drop")).toHaveLength(0);
      act(() => pageDrag.over({ x: 10, y: 10 }));
      await act(async () =>
        pageDrag.drop({ kind: "files", paths: ["/music/Mandria.mp3"] }, { x: 10, y: 10 }),
      );
      expect(tanda).not.toHaveClass("drop-hover");
      expect(called(calls, "milonga_drop")[0].args).toEqual({
        paths: ["/music/Mandria.mp3"],
        target: { kind: "tanda", index: 1 },
      });
    });

    it("puts a saved tanda dragged from the library in as a new tanda where it's let go", async () => {
      const calls = await renderPane(twoTandas, { milonga_insert_saved: () => twoTandas });
      const tanda = screen.getByRole("region", { name: "Tanda 1" });
      aimAt(tanda);
      act(() => pageDrag.over({ x: 10, y: 10 }));
      expect(tanda).toHaveClass("drop-hover");
      await act(async () => pageDrag.drop({ kind: "savedTanda", id: "s1" }, { x: 10, y: 10 }));
      expect(tanda).not.toHaveClass("drop-hover");
      // Rust puts it after the tanda it was dropped on.
      expect(called(calls, "milonga_insert_saved")[0].args).toEqual({
        id: "s1",
        target: { kind: "tanda", index: 0 },
      });
      expect(called(calls, "milonga_drop")).toHaveLength(0);
      // Missing every target: where to drop.
      aimAt(screen.getByRole("heading", { name: new RegExp(twoTandas.name) }));
      await act(async () => pageDrag.drop({ kind: "savedTanda", id: "s1" }, { x: 10, y: 10 }));
      expect(await screen.findByText(MISSED_DROP)).toBeInTheDocument();
      expect(called(calls, "milonga_insert_saved")).toHaveLength(1);
    });

    it("leaves a drop on the library (which takes its own) alone", async () => {
      const calls = await renderPane(twoTandas);
      const library = document.createElement("aside");
      library.setAttribute(OWN_DROP_ATTRIBUTE, "");
      document.body.append(library);
      aimAt(library);
      act(() => fakeDrop.current!.over());
      expect(screen.getByRole("region", { name: "Tanda 1" })).not.toHaveClass("drop-hover");
      await act(async () => fakeDrop.current!.drop(["/music/a.mp3"]));
      expect(screen.queryByText(MISSED_DROP)).not.toBeInTheDocument();
      expect(called(calls, "milonga_drop")).toHaveLength(0);
      library.remove();
    });

    it("highlights nothing over the toolbar, but still outlines the drop zones", async () => {
      await renderPane(twoTandas);
      aimAt(screen.getByRole("heading", { name: /Untitled milonga/ }));

      act(() => fakeDrop.current!.over());

      expect(screen.getByRole("region", { name: "Milonga" })).toHaveClass("dragging");
      expect(document.querySelector(".drop-hover")).toBeNull();
    });

    it("tells the DJ about skipped and unused files", async () => {
      await renderPane(twoTandas, {
        milonga_drop: () => makeDropResult(twoTandas, { unused: 1, skipped: 1 }),
      });
      aimAt(screen.getByRole("region", { name: "Tanda 1" }));
      act(() => fakeDrop.current!.drop(["/a.mp3", "/b.mp3", "/notes.pdf"]));
      expect(
        await screen.findByText(
          "A cortina slot holds one file, so only the first of 2 was used. Skipped 1 item that isn't audio.",
        ),
      ).toBeInTheDocument();
    });

    it("opens a dropped .milonga file instead of adding it", async () => {
      const saturday = makeView({
        name: "Saturday",
        path: "/m/Saturday.milonga",
        tandas: [makeTanda(["A"])],
      });
      const calls = await renderPane(makeView(), { milonga_open: () => done(saturday) });

      act(() => fakeDrop.current!.drop(["/m/Saturday.milonga"]));

      expect(await screen.findByRole("heading", { name: "Saturday" })).toBeInTheDocument();
      expect(called(calls, "milonga_open")[0].args).toEqual({
        path: "/m/Saturday.milonga",
        stop: false,
      });
      expect(called(calls, "milonga_drop")).toHaveLength(0);
    });

    it("shows errors from the Rust side", async () => {
      await renderPane(twoTandas, {
        milonga_drop: () => Promise.reject("there is no tanda 5"),
      });
      aimAt(screen.getByRole("region", { name: "Tanda 1" }));
      act(() => fakeDrop.current!.drop(["/a.mp3"]));
      expect(await screen.findByRole("alert")).toHaveTextContent("there is no tanda 5");
    });
  });

  describe("renaming", () => {
    const saturday = makeView({ name: "Saturday", path: "/m/Saturday.milonga" });
    const nameField = () => screen.getByRole("textbox", { name: "Milonga name" });

    it("renames the milonga in place", async () => {
      const user = userEvent.setup();
      const calls = await renderPane(saturday, {
        milonga_edit: () => ({ ...saturday, name: "Milonga del Sábado", dirty: true }),
      });

      await user.click(screen.getByRole("button", { name: "Saturday" }));
      expect(nameField()).toHaveValue("Saturday");
      expect(nameField()).toHaveFocus();
      await user.clear(nameField());
      await user.type(nameField(), "  Milonga del Sábado {Enter}");

      expect(
        await screen.findByRole("heading", { name: "Milonga del Sábado, unsaved changes" }),
      ).toBeInTheDocument();
      expect(called(calls, "milonga_edit").map((c) => c.args)).toEqual([
        { edit: { kind: "setTitle", title: "Milonga del Sábado" } },
      ]);
    });

    it("goes back to the file's name when the name is emptied, also on clicking away", async () => {
      const user = userEvent.setup();
      const calls = await renderPane(saturday, { milonga_edit: () => saturday });
      await user.click(screen.getByRole("button", { name: "Saturday" }));
      await user.clear(nameField());
      await user.click(document.body);
      await waitFor(() => expect(called(calls, "milonga_edit")).toHaveLength(1));
      expect(called(calls, "milonga_edit")[0].args).toEqual({
        edit: { kind: "setTitle", title: null },
      });
      expect(screen.queryByRole("textbox", { name: "Milonga name" })).not.toBeInTheDocument();
    });

    it("changes nothing on Escape, or when the name stays the same", async () => {
      const user = userEvent.setup();
      const calls = await renderPane(saturday);
      await user.click(screen.getByRole("button", { name: "Saturday" }));
      await user.type(nameField(), "Domingo{Escape}");
      // The keyboard's focus goes back to the name.
      expect(screen.getByRole("button", { name: "Saturday" })).toHaveFocus();

      await user.click(screen.getByRole("button", { name: "Saturday" }));
      expect(nameField()).toHaveValue("Saturday");
      await user.type(nameField(), "{Enter}");
      expect(screen.getByRole("button", { name: "Saturday" })).toHaveFocus();
      expect(called(calls, "milonga_edit")).toHaveLength(0);
    });

    it("never renames a milonga opened while the name was being typed", async () => {
      const user = userEvent.setup();
      const sunday = makeView({ name: "Sunday", path: "/m/Sunday.milonga" });
      const calls = await renderPane(saturday, { milonga_open: () => done(sunday) });
      await user.click(screen.getByRole("button", { name: "Saturday" }));
      await user.type(nameField(), " night");

      // A .milonga file dropped from Finder opens without taking the focus.
      act(() => fakeDrop.current!.drop(["/m/Sunday.milonga"]));
      expect(await screen.findByRole("button", { name: "Sunday" })).toBeInTheDocument();
      expect(screen.queryByRole("textbox", { name: "Milonga name" })).not.toBeInTheDocument();
      await user.click(document.body);
      expect(called(calls, "milonga_edit")).toHaveLength(0);
    });

    it("suggests the name as the file name when saving, without slashes", async () => {
      const calls = await renderPane(makeView({ name: "Sábado 12/6: práctica" }), {
        "plugin:dialog|save": () => null,
      });
      await act(() => void useMilongaStore.getState().saveAs());
      await waitFor(() => expect(called(calls, "plugin:dialog|save")).toHaveLength(1));
      const { options } = called(calls, "plugin:dialog|save")[0].args as {
        options: { defaultPath: string };
      };
      expect(options.defaultPath).toBe("Sábado 12-6- práctica.milonga");
    });

    it("turns a name into a file name any system takes", () => {
      expect(fileNameFor("¿Qué? <Tango|Vals>")).toBe("¿Qué- -Tango-Vals-");
      expect(fileNameFor('Milonga "del" *Sábado*...  ')).toBe("Milonga -del- -Sábado-");
      expect(fileNameFor("...")).toBe("Untitled milonga");
    });
  });

  describe("the Saved badge", () => {
    const saturday = { ...twoTandas, name: "Saturday", path: "/m/Saturday.milonga" };
    const badge = () => screen.queryByText("Saved");

    it("shows for five seconds after a save, in the dot's place", async () => {
      vi.useFakeTimers({ shouldAdvanceTime: true });
      try {
        await renderPane(saturday, { milonga_save: () => ({ ...saturday, dirty: false }) });
        expect(screen.getByTitle("Unsaved changes")).toBeInTheDocument();
        expect(badge()).toBeNull();
        await act(() => useMilongaStore.getState().save());
        expect(badge()).toBeInTheDocument();
        // Said aloud: a live region.
        expect(badge()).toHaveAttribute("role", "status");
        expect(screen.queryByTitle("Unsaved changes")).toBeNull();
        await act(() => vi.advanceTimersByTimeAsync(4900));
        expect(badge()).toBeInTheDocument();
        await act(() => vi.advanceTimersByTimeAsync(200));
        expect(badge()).toBeNull();
      } finally {
        vi.useRealTimers();
      }
    });

    it("starts its five seconds again on a second save, and goes when another milonga opens", async () => {
      vi.useFakeTimers({ shouldAdvanceTime: true });
      try {
        await renderPane(saturday, {
          milonga_save: () => ({ ...saturday, dirty: false }),
          milonga_new: () => done(makeView()),
        });
        await act(() => useMilongaStore.getState().save());
        await act(() => vi.advanceTimersByTimeAsync(4000));
        await act(() => useMilongaStore.getState().save());
        await act(() => vi.advanceTimersByTimeAsync(4000));
        expect(badge()).toBeInTheDocument();
        // Another milonga: not its save.
        await act(() => useMilongaStore.getState().newMilonga());
        expect(badge()).toBeNull();
      } finally {
        vi.useRealTimers();
      }
    });

    it("doesn't show for a Save As cancelled in its dialog, and gives way to the dot", async () => {
      await renderPane(twoTandas, { "plugin:dialog|save": () => null });
      await act(() => useMilongaStore.getState().saveAs());
      expect(badge()).toBeNull();
      // Saved, then changed again: the dot at once.
      act(() =>
        useMilongaStore.setState((s) => ({
          saves: s.saves + 1,
          savedIn: s.generation,
          view: { ...twoTandas, dirty: false },
        })),
      );
      expect(badge()).toBeInTheDocument();
      act(() => useMilongaStore.setState({ view: { ...twoTandas, dirty: true } }));
      expect(badge()).toBeNull();
      expect(screen.getByTitle("Unsaved changes")).toBeInTheDocument();
    });
  });

  describe("saving and opening", () => {
    it("asks where to save a milonga that was never saved", async () => {
      const saved = { ...twoTandas, name: "Saturday", path: "/m/Saturday.milonga", dirty: false };
      const calls = await renderPane(twoTandas, {
        "plugin:dialog|save": () => "/m/Saturday.milonga",
        milonga_save: () => saved,
      });

      await act(() => void useMilongaStore.getState().save());

      expect(await screen.findByRole("heading", { name: "Saturday" })).toBeInTheDocument();
      expect(called(calls, "milonga_save")[0].args).toEqual({ path: "/m/Saturday.milonga" });
      expect(screen.getByRole("heading", { name: "Saturday" })).toBeInTheDocument();
    });

    it("saves in place once the milonga has a file", async () => {
      const saturday = { ...twoTandas, name: "Saturday", path: "/m/Saturday.milonga" };
      const calls = await renderPane(saturday, {
        milonga_save: () => ({ ...saturday, dirty: false }),
      });

      await act(() => void useMilongaStore.getState().save());

      await waitFor(() => expect(called(calls, "milonga_save")).toHaveLength(1));
      expect(called(calls, "milonga_save")[0].args).toEqual({ path: null });
      expect(called(calls, "plugin:dialog|save")).toHaveLength(0);
    });

    it("does nothing when the save dialog is cancelled", async () => {
      const calls = await renderPane(twoTandas, { "plugin:dialog|save": () => null });

      await act(() => void useMilongaStore.getState().saveAs());

      await waitFor(() => expect(called(calls, "plugin:dialog|save")).toHaveLength(1));
      expect(called(calls, "milonga_save")).toHaveLength(0);
      expect(
        screen.getByRole("heading", { name: "Untitled milonga, unsaved changes" }),
      ).toBeInTheDocument();
    });

    it("asks before discarding unsaved changes, and keeps them on Cancel", async () => {
      const calls = await renderPane(twoTandas, {
        "plugin:dialog|message": () => "Cancel",
        milonga_new: () => done(makeView()),
      });

      await act(() => void useMilongaStore.getState().newMilonga());

      await waitFor(() => expect(called(calls, "plugin:dialog|message")).toHaveLength(1));
      expect(called(calls, "milonga_new")).toHaveLength(0);
      expect(screen.getByRole("region", { name: "Tanda 1" })).toBeInTheDocument();
    });

    it("discards unsaved changes when the DJ confirms", async () => {
      await renderPane(twoTandas, {
        "plugin:dialog|message": () => "Discard Changes",
        milonga_new: () => done(makeView()),
      });

      await act(() => void useMilongaStore.getState().newMilonga());

      expect(await screen.findByText(/Drag tracks or folders/)).toBeInTheDocument();
    });

    it("asks to save, discard or cancel, titled Close Milonga", async () => {
      const calls = await renderPane(twoTandas, {
        "plugin:dialog|message": () => "Cancel",
      });
      await act(() => void useMilongaStore.getState().newMilonga());
      await waitFor(() => expect(called(calls, "plugin:dialog|message")).toHaveLength(1));
      const asked = called(calls, "plugin:dialog|message")[0].args;
      expect(asked).toMatchObject({
        title: "Close Milonga",
        message: expect.stringContaining("haven't been saved and will be lost"),
        buttons: { YesNoCancelCustom: ["Save Milonga and Close", "Discard Changes", "Cancel"] },
      });
    });

    it("saves the changes first, then goes on, when the DJ chooses to", async () => {
      const saved = { ...twoTandas, path: "/m/Saturday.milonga", dirty: false };
      const calls = await renderPane(
        { ...twoTandas, path: "/m/Saturday.milonga" },
        {
          "plugin:dialog|message": () => "Save Milonga and Close",
          milonga_save: () => saved,
          milonga_new: () => done(makeView()),
        },
      );
      await act(() => void useMilongaStore.getState().newMilonga());
      expect(await screen.findByText(/Drag tracks or folders/)).toBeInTheDocument();
      expect(calls.map((c) => c.cmd).filter((c) => c.startsWith("milonga_"))).toContain(
        "milonga_save",
      );
      const order = calls.map((c) => c.cmd);
      expect(order.indexOf("milonga_save")).toBeLessThan(order.indexOf("milonga_new"));
    });

    it("doesn't go on if saving is cancelled in the Save dialog", async () => {
      const calls = await renderPane(twoTandas, {
        "plugin:dialog|message": () => "Save Milonga and Close",
        "plugin:dialog|save": () => null,
        milonga_new: () => done(makeView()),
      });
      await act(() => void useMilongaStore.getState().newMilonga());
      await waitFor(() => expect(called(calls, "plugin:dialog|save")).toHaveLength(1));
      expect(called(calls, "milonga_new")).toHaveLength(0);
      expect(screen.getByRole("region", { name: "Tanda 1" })).toBeInTheDocument();
    });

    it("saves an untitled milonga to the file picked first, then goes on", async () => {
      const saved = { ...twoTandas, path: "/m/Friday.milonga", dirty: false };
      const calls = await renderPane(twoTandas, {
        "plugin:dialog|message": () => "Save Milonga and Close",
        "plugin:dialog|save": () => "/m/Friday.milonga",
        milonga_save: () => saved,
        milonga_new: () => done(makeView()),
      });
      await act(() => void useMilongaStore.getState().newMilonga());
      expect(await screen.findByText(/Drag tracks or folders/)).toBeInTheDocument();
      expect(called(calls, "milonga_save").map((c) => c.args)).toEqual([
        { path: "/m/Friday.milonga" },
      ]);
    });

    it("doesn't go on if saving fails, and says why", async () => {
      const calls = await renderPane(
        { ...twoTandas, path: "/m/Saturday.milonga" },
        {
          "plugin:dialog|message": () => "Save Milonga and Close",
          milonga_save: () => {
            throw new Error("The disk is full");
          },
          milonga_new: () => done(makeView()),
        },
      );
      await act(() => void useMilongaStore.getState().newMilonga());
      expect(await screen.findByRole("alert")).toHaveTextContent("The disk is full");
      expect(called(calls, "milonga_new")).toHaveLength(0);
    });

    it("opens the file picked in the Open dialog without asking when nothing is unsaved", async () => {
      const saturday = makeView({
        name: "Saturday",
        path: "/m/Saturday.milonga",
        tandas: [makeTanda(["A"])],
      });
      const calls = await renderPane(makeView(), {
        "plugin:dialog|open": () => "/m/Saturday.milonga",
        milonga_open: () => done(saturday),
      });

      await act(() => void useMilongaStore.getState().open());

      expect(await screen.findByRole("heading", { name: "Saturday" })).toBeInTheDocument();
      expect(called(calls, "plugin:dialog|message")).toHaveLength(0);
    });

    it("shows why a file could not be opened", async () => {
      await renderPane(makeView(), {
        "plugin:dialog|open": () => "/m/Broken.milonga",
        milonga_open: () => Promise.reject("not a valid milonga file: expected value at line 1"),
      });

      await act(() => void useMilongaStore.getState().open());

      expect(await screen.findByRole("alert")).toHaveTextContent("not a valid milonga file");
      expect(screen.getByRole("heading", { name: "Untitled milonga" })).toBeInTheDocument();
    });
  });
});
