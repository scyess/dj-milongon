import { describe, expect, it } from "vitest";
import { fileName } from "./path";

describe("fileName", () => {
  it("takes the last part of a macOS path", () => {
    expect(fileName("/Users/dj/Music/Di Sarli/Bahía Blanca.mp3")).toBe("Bahía Blanca.mp3");
  });

  it("takes the last part of a Windows path", () => {
    expect(fileName("C:\\Users\\dj\\Music\\Di Sarli\\Bahía Blanca.mp3")).toBe("Bahía Blanca.mp3");
    expect(fileName("\\\\server\\music\\Corazón.flac")).toBe("Corazón.flac");
  });

  it("names a folder given with a trailing separator", () => {
    expect(fileName("/Users/dj/Cortinas/")).toBe("Cortinas");
    expect(fileName("D:\\Cortinas\\")).toBe("Cortinas");
  });

  it("keeps a bare name, and a path with no name, as they are", () => {
    expect(fileName("Corazón.flac")).toBe("Corazón.flac");
    expect(fileName("/")).toBe("/");
  });
});
