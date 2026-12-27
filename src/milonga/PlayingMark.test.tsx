import { act, render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { usePlayerStore } from "../player/playerStore";
import { makePlayback } from "../test/player";
import { PlayingMark } from "./PlayingMark";

describe("PlayingMark", () => {
  it("moves while playing, and is still while paused", () => {
    act(() => usePlayerStore.setState({ playback: makePlayback({ state: "playing" }) }));
    const { container } = render(<PlayingMark />);
    expect(screen.getByRole("img", { name: "Playing" })).toHaveAttribute(
      "src",
      expect.stringContaining("playing.png"),
    );
    // Still for a DJ whose system asks for less motion.
    const still = container.querySelector("source");
    expect(still).toHaveAttribute("media", "(prefers-reduced-motion: reduce)");
    expect(still).toHaveAttribute("srcset", expect.stringContaining("playing-still.png"));
    act(() => usePlayerStore.setState({ playback: makePlayback({ state: "paused" }) }));
    expect(screen.getByRole("img", { name: "Paused" })).toHaveAttribute(
      "src",
      expect.stringContaining("playing-still.png"),
    );
    expect(container.querySelector("source")).toBeNull();
  });
});
