import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { useDragResize } from "./useDragResize";

/** A handle that resizes from 100, along x. */
function Handle(props: {
  onLive: (value: number | null) => void;
  onCommit: (value: number) => void;
  isolate?: boolean;
}) {
  const drag = useDragResize({
    axis: "x",
    begin: () => 100,
    move: (from, by) => from + by,
    ...props,
  });
  return <div role="separator" {...drag} />;
}

function setup(isolate = false) {
  const live = vi.fn<(value: number | null) => void>();
  const commit = vi.fn<(value: number) => void>();
  const outside = vi.fn();
  render(
    <div onPointerDown={outside}>
      <Handle onLive={live} onCommit={commit} isolate={isolate} />
    </div>,
  );
  const handle = screen.getByRole("separator");
  const press = (more = {}) =>
    fireEvent.pointerDown(handle, { button: 0, clientX: 0, pointerId: 1, ...more });
  const move = (x: number, buttons = 1) => fireEvent.pointerMove(handle, { clientX: x, buttons });
  return { handle, live, commit, outside, press, move };
}

describe("dragging a resize handle", () => {
  it("shows the value live once moved 3 px, and commits it when let go", () => {
    const { handle, live, commit, press, move } = setup();
    press();
    move(2); // a wobble
    move(20);
    move(30);
    fireEvent.pointerUp(handle);
    expect(live.mock.calls.map(([v]) => v)).toEqual([120, 130, null]);
    expect(commit.mock.calls).toEqual([[130]]);
  });

  it("commits nothing for a click, a cancel, or the right button", () => {
    const { handle, commit, press, move } = setup();
    press();
    fireEvent.pointerUp(handle);
    press();
    move(40);
    fireEvent.pointerCancel(handle);
    press({ button: 2 });
    move(40);
    press({ ctrlKey: true });
    move(40);
    fireEvent.pointerUp(handle);
    expect(commit).not.toHaveBeenCalled();
  });

  it("keeps the value when the capture is lost, or no button is held any more", () => {
    const { handle, commit, press, move } = setup();
    press();
    move(40);
    fireEvent(handle, new Event("lostpointercapture", { bubbles: true }));
    press();
    move(50);
    move(70, 0);
    expect(commit.mock.calls).toEqual([[140], [150]]);
  });

  it("clears its live value if the handle goes mid-drag", () => {
    const { live, press, move } = setup();
    press();
    move(40);
    act(() => cleanup());
    expect(live).toHaveBeenLastCalledWith(null);
  });

  it("keeps its presses from what's around it, if asked", () => {
    const around = setup();
    around.press();
    expect(around.outside).toHaveBeenCalled();
    cleanup();
    const isolated = setup(true);
    isolated.press();
    expect(isolated.outside).not.toHaveBeenCalled();
  });
});
