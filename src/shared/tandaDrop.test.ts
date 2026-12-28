import { afterEach, describe, expect, it } from "vitest";
import { overTandaDrop, TANDA_DROP_ATTRIBUTE } from "./tandaDrop";

describe("where a tanda dragged from the milonga goes into the library", () => {
  afterEach(() => document.body.replaceChildren());

  it("is found by the marked areas' bounds, whatever is on top of them", () => {
    // The library, and the dragged tanda's picture over it (on top, under
    // the pointer): the library is still found.
    const library = document.createElement("aside");
    library.setAttribute(TANDA_DROP_ATTRIBUTE, "");
    library.getBoundingClientRect = () =>
      ({ left: 300, right: 500, top: 0, bottom: 400 }) as DOMRect;
    const picture = document.createElement("div");
    picture.getBoundingClientRect = () =>
      ({ left: 280, right: 600, top: 20, bottom: 300 }) as DOMRect;
    document.body.append(library, picture);
    expect(overTandaDrop(350, 50)).toBe(true);
    expect(overTandaDrop(299, 50)).toBe(false);
    expect(overTandaDrop(500, 50), "its right edge is outside").toBe(false);
    expect(overTandaDrop(350, 400)).toBe(false);
  });

  it("is nowhere while nothing is marked (the library popped out)", () => {
    expect(overTandaDrop(350, 50)).toBe(false);
  });
});
