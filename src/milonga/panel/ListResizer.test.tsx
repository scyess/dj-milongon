import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useRef, useState } from "react";
import { beforeEach, describe, expect, it } from "vitest";
import { initialPreferencesState, usePreferencesStore } from "../../settings/preferencesStore";
import { fakeBackend } from "../../test/milonga";
import { settingsHandlers } from "../../test/settings";
import { ListResizer } from "./ListResizer";

/**
 * A list `natural` px tall with the strip under it, as CortinaPicker has
 * them: the dragged height shown while dragging, else the saved one.
 */
function List({
  natural = 400,
  onDrag = () => {},
}: {
  natural?: number;
  onDrag?: (height: number | null) => void;
}) {
  const list = useRef<HTMLUListElement>(null);
  const saved = usePreferencesStore((s) => s.preferences.cortinaListHeight ?? null);
  const [dragged, setDragged] = useState<number | null>(null);
  const height = dragged ?? saved;
  return (
    <>
      <ul
        ref={(node) => {
          list.current = node;
          if (node) node.getBoundingClientRect = () => ({ height: height ?? natural }) as DOMRect;
        }}
      />
      <ListResizer
        list={list}
        height={height}
        onDrag={(next) => {
          setDragged(next);
          onDrag(next);
        }}
      />
    </>
  );
}

function setup(props: { natural?: number; onDrag?: (height: number | null) => void } = {}) {
  const calls = fakeBackend(settingsHandlers());
  render(<List {...props} />);
  const strip = screen.getByRole("separator", { name: "Cortina list height" });
  const saved = () =>
    calls
      .filter((c) => c.cmd === "preferences_set")
      .map((c) => (c.args.preferences as { cortinaListHeight: number | null }).cortinaListHeight);
  return { strip, saved };
}

const press = (strip: HTMLElement, y = 100, more = {}) =>
  fireEvent.pointerDown(strip, { button: 0, clientY: y, pointerId: 1, ...more });
const moveTo = (strip: HTMLElement, y: number, buttons = 1) =>
  fireEvent.pointerMove(strip, { clientY: y, buttons });
const release = (strip: HTMLElement, event = fireEvent.pointerUp) =>
  act(async () => {
    event(strip);
  });

describe("the strip under the cortina list", () => {
  beforeEach(() => usePreferencesStore.setState(initialPreferencesState));

  it("resizes the list as it's dragged, between 150 and 2000 px, saved once let go", async () => {
    const shown: (number | null)[] = [];
    const { strip, saved } = setup({ onDrag: (height) => shown.push(height) });
    expect(strip).toHaveAttribute("aria-valuetext", "usual height");
    press(strip);
    moveTo(strip, 250);
    expect(strip).toHaveAttribute("aria-valuenow", "550");
    moveTo(strip, -300); // too short: 150
    moveTo(strip, 300);
    await release(strip);
    expect(shown).toEqual([550, 150, 600, null]);
    expect(saved()).toEqual([600]);
    expect(strip).toHaveAttribute("aria-valuenow", "600");
    expect(strip).toHaveAttribute("aria-valuetext", "600 pixels");
  });

  it("saves nothing for a click, a wobble, a right-click, a cancel, or the same height", async () => {
    const shown: (number | null)[] = [];
    const { strip, saved } = setup({ onDrag: (height) => shown.push(height) });
    press(strip);
    await release(strip);
    // A wobble under 3 px is still a click: the list keeps its usual height.
    press(strip);
    moveTo(strip, 102);
    await release(strip);
    // Control-click is macOS's right-click.
    press(strip, 100, { ctrlKey: true });
    moveTo(strip, 300);
    // Cancelled by the system.
    press(strip);
    moveTo(strip, 300);
    await release(strip, fireEvent.pointerCancel);
    expect(saved()).toEqual([]);
    expect(shown).toEqual([null, null, 600, null]);
    // Dragged away and back to where it was saved: nothing new to save.
    await act(() => usePreferencesStore.getState().change({ cortinaListHeight: 400 }));
    press(strip);
    moveTo(strip, 300);
    moveTo(strip, 100);
    await release(strip);
    expect(saved()).toEqual([400]);
  });

  it("ends a drag whose release it never saw, keeping the height", async () => {
    const { strip, saved } = setup();
    press(strip);
    moveTo(strip, 300);
    await release(strip, (node) =>
      fireEvent(node, new Event("lostpointercapture", { bubbles: true })),
    );
    expect(saved()).toEqual([600]);
    // Or no button is held any more when it next moves.
    press(strip);
    moveTo(strip, 50);
    await act(async () => {
      moveTo(strip, 0, 0);
    });
    expect(saved()).toEqual([600, 550]);
  });

  it("resizes with ↑/↓ when focused, further with Shift", async () => {
    const user = userEvent.setup();
    const { strip, saved } = setup();
    strip.focus();
    // From the list's height now (400), until a height is saved.
    await user.keyboard("{ArrowDown}{ArrowUp}{ArrowUp}");
    await user.keyboard("{Shift>}{ArrowDown}{/Shift}");
    expect(saved()).toEqual([410, 400, 390, 440]);
    // Other keys are left alone.
    await user.keyboard("{ArrowLeft}{Home}");
    expect(saved()).toHaveLength(4);
  });

  it("doesn't make a short folder's list taller with ↑", async () => {
    const user = userEvent.setup();
    const { strip, saved } = setup({ natural: 60 });
    strip.focus();
    await user.keyboard("{ArrowUp}");
    expect(saved()).toEqual([]);
    await user.keyboard("{ArrowDown}");
    expect(saved()).toEqual([150]);
  });

  it("goes back to the list's usual height on a double-click", async () => {
    const user = userEvent.setup();
    const { strip, saved } = setup();
    await act(() => usePreferencesStore.getState().change({ cortinaListHeight: 700 }));
    await user.dblClick(strip);
    expect(saved().slice(-1)).toEqual([null]);
    expect(strip).toHaveAttribute("aria-valuetext", "usual height");
  });
});
