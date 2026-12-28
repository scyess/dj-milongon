import { describe, expect, it } from "vitest";
import { DEFAULT_COLUMNS } from "./trackColumns";
import {
  draggableDivider,
  partnerOf,
  splitterMove,
  splitWidths,
  tableMinWidth,
  TITLE_MIN,
  widthVariables,
  withWidths,
  type TableWidths,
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

  it("become CSS variables, the dragged ones over the saved, with the table's least width", () => {
    const order = ["title", "singer", "year", "genre"] as const;
    expect(
      widthVariables({ genre: 90, singer: 140 }, { singer: 160, year: 40 }, order, TABLE),
    ).toEqual({
      "--w-genre": "90px",
      "--w-singer": "160px",
      "--w-year": "40px",
      "--table-min": `${TITLE_MIN + 160 + 40 + 90}px`,
    });
    expect(widthVariables({}, null, ["title"], TABLE)).toEqual({ "--table-min": `${TITLE_MIN}px` });
  });
});

const TABLE: TableWidths = {
  usual: {
    orchestra: "25%",
    singer: "15%",
    year: 50,
    genre: 60,
    time: 50,
    preview: 44,
    album: "10%",
    bitRate: 60,
    bpm: 50,
    rating: 90,
    comments: 44,
    path: 250,
  },
  fixed: 0,
  floor: 0,
};

describe("a table's least width", () => {
  it("leaves the title its room beside the columns shown, at their usual widths or the DJ's", () => {
    expect(tableMinWidth(["title", "year", "genre"], {}, TABLE)).toBe(TITLE_MIN + 50 + 60);
    expect(tableMinWidth(["title", "year", "path"], { path: 400 }, TABLE)).toBe(
      TITLE_MIN + 50 + 400,
    );
    // A share of the whole table: the rest must hold the title and the others.
    expect(tableMinWidth(["orchestra", "title", "singer", "year"], {}, TABLE)).toBe(
      Math.ceil((TITLE_MIN + 50) / 0.6),
    );
    // Resized, a share is pixels.
    expect(tableMinWidth(["orchestra", "title"], { orchestra: 200 }, TABLE)).toBe(TITLE_MIN + 200);
    // A hidden column's width counts for nothing.
    expect(tableMinWidth(["title"], { path: 400 }, TABLE)).toBe(TITLE_MIN);
  });

  it("counts the table's other columns, and is never less than its floor", () => {
    expect(tableMinWidth(["title"], {}, { ...TABLE, fixed: 32 })).toBe(TITLE_MIN + 32);
    expect(tableMinWidth(["title", "year"], {}, { ...TABLE, floor: 720 })).toBe(720);
  });
});
