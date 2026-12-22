import { describe, expect, it } from "vitest";
import { USUAL_COLUMNS as DEFAULT_COLUMNS } from "./trackColumns";
import {
  draggableDivider,
  partnerOf,
  splitterMove,
  splitWidths,
  widthVariables,
  withWidths,
} from "./columnWidths";

const measured = (width: number, other: number | null, titleRoom = 1000) => ({
  width,
  other,
  titleRoom,
});

describe("a column's divider, as a splitter", () => {
  it("is given way by the next column that can change width", () => {
    expect(partnerOf(DEFAULT_COLUMNS, "orchestra")).toBe("singer");
    expect(partnerOf(["orchestra", "title", "singer"], "orchestra")).toBe("title");
    // 🎧 can't: past it.
    expect(partnerOf(["year", "preview", "genre"], "year")).toBe("genre");
    // Nothing after it can: the last one before 🎧 in the usual order.
    expect(partnerOf(DEFAULT_COLUMNS, "time")).toBeNull();
  });

  it("can be dragged after every column but 🎧, and the title with something after it", () => {
    expect(draggableDivider(DEFAULT_COLUMNS, "title")).toBe(true);
    expect(draggableDivider(DEFAULT_COLUMNS, "preview")).toBe(false);
    expect(draggableDivider(["orchestra", "title", "preview"], "title")).toBe(false);
  });

  it("moves as far as both columns' limits allow", () => {
    expect(splitterMove(40, 100, 100)).toBe(40);
    // The partner can't go below 30 px, nor the column itself.
    expect(splitterMove(200, 100, 100)).toBe(70);
    expect(splitterMove(-200, 100, 100)).toBe(-70);
    // The title giving way: as far as its room (it keeps 30 px).
    expect(splitterMove(500, 100, null, 250)).toBe(250);
    expect(splitterMove(900, 100, null)).toBe(700);
    // Both already past their limits (a very wide pane): nowhere.
    expect(splitterMove(10, 900, 900)).toBe(0);
  });
});

describe("the widths a divider's move saves", () => {
  it("are whole pixels, the column and its partner by as much", () => {
    expect(splitWidths("orchestra", "singer", 30.6, measured(100.4, 100.4))).toEqual({
      orchestra: 131,
      singer: 69,
    });
  });

  it("are only the partner's for the title's divider, the title keeping 30 px", () => {
    expect(splitWidths("title", "orchestra", 40, measured(300, 100))).toEqual({ orchestra: 60 });
    expect(splitWidths("title", "orchestra", -400, measured(300, 100))).toEqual({
      orchestra: 370,
    });
    expect(splitWidths("title", "orchestra", 200, measured(300, 100))).toEqual({ orchestra: 30 });
  });

  it("are the column's alone when the title, or nothing, gives way: never past the title's room", () => {
    expect(splitWidths("time", null, 20, measured(52, null))).toEqual({ time: 72 });
    expect(splitWidths("orchestra", "title", 500, measured(100, null, 120))).toEqual({
      orchestra: 220,
    });
  });
});

describe("the saved widths", () => {
  it("take changes, a null putting a column back to its usual width", () => {
    expect(withWidths({ genre: 90, singer: 140 }, { genre: null, year: 70 })).toEqual({
      singer: 140,
      year: 70,
    });
  });

  it("become CSS variables, the dragged ones over the saved", () => {
    expect(widthVariables({ genre: 90, singer: 140 }, { singer: 160, year: 40 })).toEqual({
      "--w-genre": "90px",
      "--w-singer": "160px",
      "--w-year": "40px",
    });
    expect(widthVariables({}, null)).toEqual({});
  });
});
