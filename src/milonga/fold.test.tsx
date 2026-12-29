import type { ComponentProps } from "react";
import type { DragEndEvent } from "@dnd-kit/core";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { makeTanda, makeView } from "../test/milonga";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { initialPlayerState, usePlayerStore } from "../player/playerStore";
import { makePlayback, nowPlaying } from "../test/player";
import { FoldAllTandas } from "./FoldAllTandas";
import { initialFoldState, openGrown, tandaReceiving, useFoldStore } from "./foldStore";
import { MilongaList } from "./MilongaList";
import { initialMilongaState, useMilongaStore } from "./milongaStore";
import { tandaOfTrack, useReveal } from "./useReveal";

/** dnd-kit's handlers, called as it would (jsdom has no layout): see MilongaList.test.tsx. */
const dnd = vi.hoisted(() => ({
  props: null as null | Record<string, ((event: unknown) => unknown) | undefined>,
}));
vi.mock("@dnd-kit/core", async (importOriginal) => {
  const real = await importOriginal<typeof import("@dnd-kit/core")>();
  return {
    ...real,
    DndContext: (props: ComponentProps<typeof real.DndContext>) => {
      dnd.props = props as unknown as typeof dnd.props;
      return <real.DndContext {...props} />;
    },
  };
});

const drag = (active: string, over: string | null = null) =>
  ({ active: { id: active }, over: over ? { id: over } : null }) as unknown as DragEndEvent;

async function fire(handler: "onDragStart" | "onDragOver" | "onDragEnd", event: DragEndEvent) {
  await act(async () => {
    await dnd.props![handler]!(event);
  });
}

const view = makeView({
  tandas: [makeTanda(["Recuerdo", "La yumba"]), makeTanda(["Gallo ciego"])],
});
/** The store's own select (the tests' fake select records calls only). */
const initialSelect = useMilongaStore.getState().select;
const fold = (name: string) => screen.getByRole("button", { name: `${name} tracks` });
const table = (name: string) => screen.queryByRole("table", { name: `${name} tracks` });

describe("folding tandas", () => {
  const edit = vi.fn(async () => {});
  const select = vi.fn();

  beforeEach(() => {
    edit.mockClear();
    select.mockClear();
    useFoldStore.setState(initialFoldState);
    usePlayerStore.setState(initialPlayerState);
    usePreferencesStore.setState(initialPreferencesState);
    useMilongaStore.setState({ ...initialMilongaState, view, edit, select });
    render(
      <>
        <FoldAllTandas />
        <MilongaList view={view} hover={null} />
      </>,
    );
  });

  it("folds a tanda to its header, saying how many tracks it has, and opens it again", async () => {
    const user = userEvent.setup();
    expect(fold("Tanda 1")).toHaveAttribute("aria-expanded", "true");

    await user.click(fold("Tanda 1"));
    expect(table("Tanda 1")).not.toBeInTheDocument();
    expect(fold("Tanda 1")).toHaveAttribute("aria-expanded", "false");
    expect(screen.getByText("2 tracks")).toBeInTheDocument();
    // The other tanda stays open; the click wasn't the header's (no selection).
    expect(table("Tanda 2")).toBeInTheDocument();
    expect(select).not.toHaveBeenCalled();

    await user.click(fold("Tanda 1"));
    expect(table("Tanda 1")).toBeInTheDocument();
    expect(screen.queryByText("2 tracks")).not.toBeInTheDocument();
  });

  it("shows the playing mark on a folded tanda's header while one of its tracks plays", async () => {
    const user = userEvent.setup();
    act(() =>
      usePlayerStore.setState({
        playback: makePlayback({
          state: "playing",
          current: nowPlaying({ kind: "track", tanda: 1, index: 0 }, 1000),
        }),
      }),
    );
    await user.click(fold("Tanda 2"));
    const mark = screen.getByRole("img", { name: "Playing" });
    expect(mark.closest("header")).toHaveTextContent("1 track");
  });

  it("takes a track dragged onto a folded tanda at its end, and opens it", async () => {
    const user = userEvent.setup();
    await user.click(fold("Tanda 1"));
    await fire("onDragStart", drag("track:1:0"));
    await fire("onDragOver", drag("track:1:0", "tracks:0"));
    // Not moved there while dragging: its own tanda keeps its row (a folded
    // tanda draws none, so what's under the pointer would move up).
    expect(table("Tanda 2")).toHaveTextContent("Gallo ciego");
    await fire("onDragEnd", drag("track:1:0", "tracks:0"));
    expect(edit).toHaveBeenCalledWith({
      kind: "moveTrack",
      from: { tanda: 1, index: 0 },
      to: { tanda: 0, index: 2 },
    });
    expect(table("Tanda 1")).toBeInTheDocument();
  });

  it("takes a folded tanda's tracks out of the selection", async () => {
    const user = userEvent.setup();
    const [first, second] = view.tandas;
    useMilongaStore.setState({
      select: initialSelect,
      selection: {
        kind: "rows",
        rows: [
          { kind: "track", at: { tanda: 0, index: 1 } },
          { kind: "track", at: { tanda: 1, index: 0 } },
        ],
      },
    });
    await user.click(fold("Tanda 1"));
    expect(useMilongaStore.getState().selection).toEqual({
      kind: "track",
      at: { tanda: 1, index: 0 },
    });
    expect(useFoldStore.getState().folded).toEqual(new Set([first!.id]));
    await user.click(screen.getByRole("button", { name: "Fold all" }));
    expect(useMilongaStore.getState().selection).toBeNull();
    expect(useFoldStore.getState().folded).toEqual(new Set([first!.id, second!.id]));
  });

  it("folds every tanda with Fold all, then opens them with Open all", async () => {
    const user = userEvent.setup();
    await user.click(fold("Tanda 2"));
    // One folded: Fold all folds the rest.
    await user.click(screen.getByRole("button", { name: "Fold all" }));
    expect(table("Tanda 1")).not.toBeInTheDocument();
    expect(table("Tanda 2")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Open all" }));
    expect(table("Tanda 1")).toBeInTheDocument();
    expect(table("Tanda 2")).toBeInTheDocument();
  });
});

describe("Fold all", () => {
  it("is off with no tanda", () => {
    useMilongaStore.setState({ ...initialMilongaState, view: makeView({ tandas: [] }) });
    render(<FoldAllTandas />);
    expect(screen.getByRole("button", { name: "Fold all" })).toBeDisabled();
  });
});

describe("tandaReceiving", () => {
  it("names the tanda a drop puts tracks into, and none for a new tanda or a tanda moved", () => {
    const [first, second] = view.tandas;
    const at = { tanda: 1, index: 0 };
    expect(tandaReceiving(view, { kind: "moveTrack", from: { tanda: 0, index: 0 }, to: at })).toBe(
      second!.id,
    );
    expect(tandaReceiving(view, { kind: "moveCortinaToTrack", slot: 0, to: at })).toBe(second!.id);
    expect(
      tandaReceiving(view, {
        kind: "moveItems",
        ids: [],
        to: { kind: "tanda", tanda: 0, index: 0 },
      }),
    ).toBe(first!.id);
    expect(
      tandaReceiving(view, { kind: "moveItems", ids: [], to: { kind: "newTanda", at: 1 } }),
    ).toBeNull();
    expect(tandaReceiving(view, { kind: "moveTanda", from: 0, to: 1 })).toBeNull();
  });
});

describe("tandaOfTrack", () => {
  it("names the tanda of a track a change shows at, and none for anything else", () => {
    const [first, second] = view.tandas;
    const track = second!.tracks[0]!.id;
    expect(tandaOfTrack(view, { kind: "item", id: track })).toBe(second!.id);
    expect(tandaOfTrack(view, { kind: "place", id: track })).toBe(second!.id);
    // A tanda itself, the title, or no view: nothing to open.
    expect(tandaOfTrack(view, { kind: "item", id: first!.id })).toBeNull();
    expect(tandaOfTrack(view, { kind: "title" })).toBeNull();
    expect(tandaOfTrack(null, { kind: "item", id: track })).toBeNull();
  });
});

describe("a folded tanda's header", () => {
  it("says how many of its tracks are missing", async () => {
    const tanda = makeTanda(["Recuerdo", "La yumba", "Gallo ciego"]);
    tanda.tracks[1] = { ...tanda.tracks[1]!, missing: true };
    const withMissing = makeView({ tandas: [tanda] });
    useMilongaStore.setState({ ...initialMilongaState, view: withMissing });
    useFoldStore.setState({ folded: new Set([tanda.id]) });
    render(<MilongaList view={withMissing} hover={null} />);
    expect(screen.getByText("3 tracks")).toHaveTextContent("3 tracks · 1 missing");
  });
});

describe("an undo or redo", () => {
  function Revealing() {
    useReveal();
    return null;
  }

  it("opens the folded tanda its change shows in", async () => {
    const [, second] = view.tandas;
    useMilongaStore.setState({ ...initialMilongaState, view });
    useFoldStore.setState({ folded: new Set([second!.id]) });
    render(<Revealing />);
    act(() =>
      useMilongaStore.setState({
        reveal: { focus: { kind: "item", id: second!.tracks[0]!.id }, n: 1 },
      }),
    );
    expect(useFoldStore.getState().folded.has(second!.id)).toBe(false);
  });
});

describe("a folded tanda the library put tracks in", () => {
  beforeEach(() => useFoldStore.setState(initialFoldState));

  it("opens to show them (➡, the library's undo), as a drop into it does", () => {
    const [first, second] = view.tandas;
    useFoldStore.setState({ folded: new Set([first.id, second.id]) });
    const grown = {
      ...view,
      tandas: [{ ...first, tracks: [...first.tracks, ...second.tracks] }, second],
    };
    openGrown(view, grown);
    expect(useFoldStore.getState().folded).toEqual(new Set([second.id]));
    // Nothing before it to compare with: nothing opens.
    openGrown(null, grown);
    expect(useFoldStore.getState().folded).toEqual(new Set([second.id]));
  });
});
