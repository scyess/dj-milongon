import { afterEach, describe, expect, it, vi } from "vitest";
import { reveal } from "./reveal";

describe("reveal", () => {
  afterEach(() => {
    document.body.innerHTML = "";
  });

  /** The page's marked parts, with what's scrolled to and highlighted. */
  const page = () => {
    document.body.innerHTML = `
      <h2 data-reveal="title">Saturday</h2>
      <section data-item-id="7"><table><tr data-item-id="8"><td>Recuerdo</td></tr></table></section>
      <section data-reveal="display">Display</section>`;
    const scrolled: string[] = [];
    const flashed: string[] = [];
    for (const element of document.querySelectorAll("[data-item-id], [data-reveal]")) {
      const text = element.textContent ?? "";
      (element as HTMLElement).scrollIntoView = vi.fn(() => scrolled.push(text));
      element.animate = vi.fn(() => {
        flashed.push(text);
        return {} as Animation;
      });
    }
    return { scrolled, flashed };
  };

  it("scrolls to the changed item and highlights it, with its tab's section", () => {
    const { scrolled, flashed } = page();
    reveal({ kind: "item", id: 8, section: "display" });
    expect(scrolled).toEqual(["Recuerdo", "Display"]);
    expect(flashed).toEqual(["Recuerdo", "Display"]);
  });

  it("highlights the milonga's sections and name", () => {
    const { flashed } = page();
    reveal({ kind: "milonga", section: "display" });
    reveal({ kind: "title" });
    expect(flashed).toEqual(["Display", "Saturday"]);
  });

  it("only scrolls to where an undone addition was", () => {
    const { scrolled, flashed } = page();
    reveal({ kind: "place", id: 7 });
    reveal({ kind: "place", id: null });
    expect(scrolled).toEqual(["Recuerdo"]);
    expect(flashed).toEqual([]);
  });
});
