import { useEffect, useRef, type ReactNode } from "react";
import { createPortal } from "react-dom";

/**
 * A modal window over the main window, on the page itself (a portal). While
 * it's open, everything behind it is `inert` (no clicks, no keyboard focus),
 * and the window-wide keys leave the milonga alone (see `modalOpen`).
 * Escape (unless `keepEscape` says it's busy with it) or a click outside
 * closes it; with two open, only the top one. Neither while `keepOpen`
 * says so (a write under way, whose outcome it must show).
 */
export function ModalDialog({
  labelledBy,
  onClose,
  keepEscape,
  keepOpen,
  className,
  children,
}: {
  labelledBy: string;
  onClose: () => void;
  keepEscape?: () => boolean;
  keepOpen?: () => boolean;
  className?: string;
  children: ReactNode;
}) {
  const backdrop = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // Everything else on the page goes inert: Tab can't leave the dialog.
    const behind = [...document.body.children].filter(
      (element) => element !== backdrop.current && !element.hasAttribute("inert"),
    );
    behind.forEach((element) => element.setAttribute("inert", ""));
    return () => behind.forEach((element) => element.removeAttribute("inert"));
  }, []);

  useEffect(() => {
    // Escape closes, wherever the focus is (even on the page itself).
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented || keepEscape?.() || keepOpen?.())
        return;
      const backdrops = document.querySelectorAll(".modal-backdrop");
      if (backdrops[backdrops.length - 1] === backdrop.current) onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose, keepEscape, keepOpen]);

  return createPortal(
    <div
      ref={backdrop}
      className="modal-backdrop"
      onClick={() => {
        if (!keepOpen?.()) onClose();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby={labelledBy}
        className={className ? `modal ${className}` : "modal"}
        // Focusable, so a click on its text keeps the focus in it.
        tabIndex={-1}
        onClick={(e) => e.stopPropagation()}
      >
        {children}
      </div>
    </div>,
    document.body,
  );
}
