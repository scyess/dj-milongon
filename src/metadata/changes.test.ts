import { describe, expect, it } from "vitest";
import type { MetadataTag } from "../ipc/bindings/MetadataTag";
import { changesOf, cleaned } from "./changes";

const tag = (name: string, values: string[]): MetadataTag => ({
  key: { kind: "standard", name },
  label: name,
  values,
  multiple: true,
  mapped: [],
});

describe("the metadata dialog's changes", () => {
  it("trims values and leaves blank ones out", () => {
    expect(cleaned([" Tango ", "", "  "])).toEqual(["Tango"]);
  });

  it("counts each value edited, added or removed, and lists only the tags changed", () => {
    const tags = [tag("TrackTitle", ["Recuerdo"]), tag("Genre", ["Tango"]), tag("Composer", [])];
    const { changes, count } = changesOf(tags, [
      ["Recuerdo "],
      ["Vals", "Milonga"],
      ["Osvaldo Pugliese"],
    ]);
    expect(changes).toEqual([
      { key: { kind: "standard", name: "Genre" }, values: ["Vals", "Milonga"] },
      { key: { kind: "standard", name: "Composer" }, values: ["Osvaldo Pugliese"] },
    ]);
    expect(count).toBe(3);
    expect(changesOf(tags, [[""], ["Tango"], [""]]).count).toBe(1);
  });

  it("counts a value cleared from several as one change", () => {
    const singers = [tag("SINGER", ["Alberto Morán", "Roberto Chanel", "Jorge Maciel"])];
    const { changes, count } = changesOf(singers, [["", "Roberto Chanel", "Jorge Maciel"]]);
    expect(count).toBe(1);
    expect(changes[0]?.values).toEqual(["Roberto Chanel", "Jorge Maciel"]);
  });
});
