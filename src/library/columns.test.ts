import { describe, expect, it } from "vitest";
import { cssWidths, eachOnce } from "../test/columns";
import shared from "../shared/columnHeader.css?raw";
import library from "./library.css?raw";
import { LIBRARY_COLUMNS } from "./columns";

describe("the library's columns", () => {
  it("know their usual widths as its CSS gives them", () => {
    const { usual } = LIBRARY_COLUMNS.table;
    const columns = Object.keys(usual) as (keyof typeof usual)[];
    expect(cssWidths(library + shared, [".library-tracks", "table"], columns)).toEqual(
      eachOnce(usual),
    );
  });
});
