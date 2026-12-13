import { useCallback, useEffect, useRef, useState } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";

/**
 * True while a modal window (Settings, About) is open over the main window. The
 * window-wide keys (⌘N, ⌘O, ⌘S; Delete, Escape on the selection) check it,
 * so they never act on the milonga behind the modal, wherever the focus is.
 */
export function modalOpen(): boolean {
  return document.querySelector('[aria-modal="true"]') !== null;
}

/**
 * Opens a modal window when Rust asks (a menu item: Settings…, About), or
 * the page does (with a `detail`: what to show), and closes it giving the
 * keyboard's focus back to where it was.
 * `subscribe` listens for Rust's request, like `onOpenSettings`: pass a
 * module-level function (a new one each render would listen again each time).
 */
export function useModalOpener<D = undefined>(
  subscribe: (handler: (detail?: D) => void) => Promise<UnlistenFn>,
) {
  const [open, setOpen] = useState(false);
  /** What it was opened for (e.g. Settings' "problem-log"), if anything. */
  const [detail, setDetail] = useState<D | undefined>(undefined);
  /** `open` for the listener, which is set up once. */
  const openRef = useRef(false);
  /** Where the keyboard's focus was, to give it back on closing. */
  const returnTo = useRef<Element | null>(null);

  useEffect(() => {
    // Subscribing is async: unsubscribe even if unmounted before it's done.
    let cancelled = false;
    let unlisten: UnlistenFn | undefined;
    subscribe((wanted) => {
      // Chosen again while open: keep where the focus was before.
      if (openRef.current) return;
      returnTo.current = document.activeElement;
      openRef.current = true;
      setDetail(wanted);
      setOpen(true);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [subscribe]);

  // The same function every render, so the modal's Escape listener stays put.
  const close = useCallback(() => {
    // A field being typed in keeps its text on blur (Settings' fade time):
    // keep it on Escape too, as on Done.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    openRef.current = false;
    setOpen(false);
  }, []);

  // The focus goes back once the modal is gone: until then, what's behind it
  // is inert and can't take the focus. (The modal's own cleanup, which lifts
  // `inert`, runs before this effect.)
  useEffect(() => {
    if (open) return;
    const target = returnTo.current;
    returnTo.current = null;
    if (target instanceof HTMLElement) target.focus();
  }, [open]);

  return { open, close, detail };
}
