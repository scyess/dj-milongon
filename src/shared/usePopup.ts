import { useEffect, useId, useRef, useState, type FocusEvent, type KeyboardEvent } from "react";
import "./popup.css";

/**
 * A popup opened by a button (the library's filter lists, its columns).
 * Opened, the keyboard goes to the popup's first `focusFirst` element.
 * Escape closes it, the keyboard going back to its button; Tabbing out of
 * it, or a press anywhere else, closes it too. `onClose` runs at each
 * close (to clear what was typed, say).
 *
 * Spread `areaProps` on what holds the button and the popup, `buttonProps`
 * on the button, `popupProps` on the popup.
 */
export function usePopup({
  focusFirst,
  onClose,
}: {
  /** A CSS selector within the popup ("input:not(:disabled)"). */
  focusFirst: string;
  onClose?: () => void;
}) {
  const [open, setOpen] = useState(false);
  const area = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const popupId = useId();

  const closing = useRef(onClose);
  useEffect(() => {
    closing.current = onClose;
  });

  /** Closes it; the keyboard back to its button if asked (Escape, the button). */
  const close = (toButton: boolean) => {
    setOpen(false);
    closing.current?.();
    if (toButton) button.current?.focus();
  };

  /** The keyboard to the popup's first `focusFirst` element (again after its own goes). */
  const focusInside = () =>
    area.current?.querySelector<HTMLElement>(`[id="${popupId}"] :is(${focusFirst})`)?.focus();

  // Opened: the keyboard goes into it.
  useEffect(() => {
    if (open) focusInside();
    // Only when it opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  // A press anywhere else closes it.
  useEffect(() => {
    if (!open) return;
    const away = (event: PointerEvent) => {
      if (area.current?.contains(event.target as Node | null)) return;
      setOpen(false);
      closing.current?.();
    };
    // In the capture phase: a press a row's star keeps to itself still closes it.
    document.addEventListener("pointerdown", away, true);
    return () => document.removeEventListener("pointerdown", away, true);
  }, [open]);

  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (event.key !== "Escape" || !open) return;
    event.preventDefault();
    event.stopPropagation();
    close(true);
  };

  /** The keyboard left it (Tab): it closes. */
  const onBlur = (event: FocusEvent<HTMLElement>) => {
    const to = event.relatedTarget;
    if (open && to instanceof Node && !event.currentTarget.contains(to)) close(false);
  };

  return {
    open,
    close,
    focusInside,
    areaProps: { ref: area, onKeyDown, onBlur },
    buttonProps: {
      ref: button,
      "aria-haspopup": "dialog" as const,
      "aria-expanded": open,
      "aria-controls": open ? popupId : undefined,
      onClick: () => (open ? close(true) : setOpen(true)),
    },
    popupProps: { id: popupId, role: "dialog" as const },
  };
}
