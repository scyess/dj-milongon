import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useRef, useState } from "react";
import { beforeEach, describe, expect, it } from "vitest";
import { fakeBackend } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { SideDivider } from "./SideDivider";

/**
 * The body the border sits in, 1000 px wide with its right edge at 1000,
 * as MilongaPane has it: the dragged width shown while dragging.
 */
function Body({ onDrag = () => {} }: { onDrag?: (width: number | null) => void }) {
  const body = useRef<HTMLDivElement>(null);
  const saved = usePreferencesStore((s) => s.preferences.sidePanelWidth);
  const [dragged, setDragged] = useState<number | null>(null);
  const width = dragged ?? saved;
  return (
    <div
      ref={(node) => {
        body.current = node;
        if (node) {
          node.getBoundingClientRect = () => ({ right: 1000, width: 1000 }) as DOMRect;
        }
      }}
    >
      <SideDivider
        body={body}
        width={width}
        onDrag={(next) => {
          setDragged(next);
          onDrag(next);
        }}
      />
    </div>
  );
}

function setup(onDrag?: (width: number | null) => void) {
  const calls = fakeBackend(settingsHandlers());
  render(<Body onDrag={onDrag} />);
  const divider = screen.getByRole("separator", { name: "Side panel width" });
  const saved = () =>
    calls
      .filter((c) => c.cmd === "preferences_set")
      .map((c) => (c.args.preferences as { sidePanelWidth: number }).sidePanelWidth);
  return { divider, saved };
}

describe("the border beside the side panel", () => {
  beforeEach(() => usePreferencesStore.setState(initialPreferencesState));

  it("resizes the panel as it's dragged, and saves the width once let go", async () => {
    const shown: (number | null)[] = [];
    const { divider, saved } = setup((width) => shown.push(width));
    expect(divider).toHaveAttribute("aria-valuenow", "300");
    expect(divider).toHaveAttribute("aria-orientation", "vertical");

    fireEvent.pointerDown(divider, { button: 0, pointerId: 1 });
    fireEvent.pointerMove(divider, { clientX: 600, buttons: 1 });
    fireEvent.pointerMove(divider, { clientX: 100, buttons: 1 }); // past 60%: held there
    expect(saved()).toEqual([]);
    expect(divider).toHaveAttribute("aria-valuenow", "600");
    await act(async () => {
      fireEvent.pointerUp(divider);
    });
    expect(shown).toEqual([395, 600, null]);
    expect(saved()).toEqual([600]);
    expect(divider).toHaveAttribute("aria-valuenow", "600");

    // Moving without pressing does nothing.
    fireEvent.pointerMove(divider, { clientX: 500, buttons: 1 });
    expect(shown).toHaveLength(3);
  });

  it("saves nothing for a click, a cancelled drag, or a right-click", async () => {
    const shown: (number | null)[] = [];
    const { divider, saved } = setup((width) => shown.push(width));
    // A click: pressed and let go without moving.
    fireEvent.pointerDown(divider, { button: 0, pointerId: 1 });
    await act(async () => {
      fireEvent.pointerUp(divider);
    });
    // Cancelled by the system: back to where it was.
    fireEvent.pointerDown(divider, { button: 0, pointerId: 1 });
    fireEvent.pointerMove(divider, { clientX: 600, buttons: 1 });
    await act(async () => {
      fireEvent.pointerCancel(divider);
    });
    // The right button, or Control-click (macOS's right-click): no drag.
    fireEvent.pointerDown(divider, { button: 2, pointerId: 1 });
    fireEvent.pointerDown(divider, { button: 0, ctrlKey: true, pointerId: 1 });
    fireEvent.pointerMove(divider, { clientX: 500, buttons: 1 });
    expect(saved()).toEqual([]);
    expect(shown).toEqual([null, 395, null]);
    expect(divider).toHaveAttribute("aria-valuenow", "300");
  });

  it("takes a press that wobbles less than 3 px for a click", async () => {
    const { divider, saved } = setup();
    fireEvent.pointerDown(divider, { button: 0, clientX: 700, pointerId: 1 });
    fireEvent.pointerMove(divider, { clientX: 702, buttons: 1 });
    await act(async () => {
      fireEvent.pointerUp(divider);
    });
    expect(saved()).toEqual([]);
  });

  it("ends a drag whose release it never saw, keeping the width", async () => {
    const { divider, saved } = setup();
    fireEvent.pointerDown(divider, { button: 0, pointerId: 1 });
    fireEvent.pointerMove(divider, { clientX: 600, buttons: 1 });
    // A menu took the pointer.
    await act(async () => {
      fireEvent(divider, new Event("lostpointercapture", { bubbles: true }));
    });
    expect(saved()).toEqual([395]);
    // Or no button is held any more when it next moves.
    fireEvent.pointerDown(divider, { button: 0, pointerId: 1 });
    fireEvent.pointerMove(divider, { clientX: 700, buttons: 1 });
    await act(async () => {
      fireEvent.pointerMove(divider, { clientX: 500, buttons: 0 });
    });
    expect(saved()).toEqual([395, 295]);
    // Hovering afterwards moves nothing.
    fireEvent.pointerMove(divider, { clientX: 800, buttons: 0 });
    expect(saved()).toEqual([395, 295]);
  });

  it("moves with the arrow keys, further with Shift, within the limits", async () => {
    const user = userEvent.setup();
    const { divider, saved } = setup();
    divider.focus();
    await user.keyboard("{ArrowLeft}");
    await user.keyboard("{Shift>}{ArrowLeft}{/Shift}");
    await user.keyboard("{ArrowRight}");
    expect(saved()).toEqual([310, 360, 350]);
    // Narrower than the narrowest: held at 260, then nothing more to save.
    await user.keyboard("{Shift>}{ArrowRight}{ArrowRight}{ArrowRight}{/Shift}");
    expect(saved()).toEqual([310, 360, 350, 300, 260]);
  });

  it("goes back to its usual width on a double-click", async () => {
    const user = userEvent.setup();
    const { divider, saved } = setup();
    await act(() => usePreferencesStore.getState().change({ sidePanelWidth: 480 }));
    await user.dblClick(divider);
    expect(saved().slice(-1)).toEqual([300]);
    expect(divider).toHaveAttribute("aria-valuenow", "300");
  });
});
