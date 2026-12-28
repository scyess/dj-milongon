import { describe, expect, it } from "vitest";
import { cssWidths, eachOnce } from "../test/columns";
import shared from "../shared/columnHeader.css?raw";
import milonga from "./milonga.css?raw";
import { TANDA_COLUMNS } from "./tandaColumns";

describe("the tandas' columns", () => {
  it("know their usual widths as their CSS gives them, and the # column's", () => {
    const { usual, fixed } = TANDA_COLUMNS.table;
    const columns = Object.keys(usual) as (keyof typeof usual)[];
    expect(cssWidths(milonga + shared, [".track-list", "table"], columns)).toEqual(eachOnce(usual));
    expect(/\.track-list \.col-index\s*\{\s*width:\s*(\d+)px/.exec(milonga)?.[1]).toBe(
      String(fixed),
    );
  });
});
