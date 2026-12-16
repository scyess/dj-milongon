/**
 * Whether `element` is a field the DJ types text into (a name, a side-panel
 * field, a search box): there ⌘Z and the Edit menu's Undo take back the
 * typing, not the milonga's last change.
 */
export function isTextField(element: Element | null): boolean {
  if (element instanceof HTMLTextAreaElement) return !element.readOnly;
  if (element instanceof HTMLInputElement) {
    const typed = ["text", "search", "url", "email", "tel", "password", "number"];
    return typed.includes(element.type) && !element.readOnly && !element.disabled;
  }
  return element instanceof HTMLElement && element.isContentEditable === true;
}

/**
 * Undo or redo (the Edit menu or its shortcut): in a text field, its typing
 * (the browser's own undo; the menu took the system's place); otherwise, or
 * with nothing typed to undo there (as in Mac apps), `milonga`, the
 * milonga's change.
 */
export function undoOrRedo(kind: "undo" | "redo", milonga: () => void) {
  // Deprecated, but the one way to reach the field's own undo history; it
  // says whether it could.
  if (isTextField(document.activeElement) && document.execCommand(kind)) return;
  milonga();
}
