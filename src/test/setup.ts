import "@testing-library/jest-dom/vitest";
import { afterEach, vi } from "vitest";
import { cleanup } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import { resetDisplayWindow } from "../display/useDisplayWindow";

// jsdom does no layout, so it has no elementFromPoint. Define one that finds
// nothing; tests that need a drop target stub it (see aimAt in ./milonga.ts).
if (!document.elementFromPoint) {
  document.elementFromPoint = () => null;
}

// jsdom has no pointer capture; the app's webviews do.
if (!Element.prototype.setPointerCapture) {
  Element.prototype.setPointerCapture = () => {};
}

// jsdom lets an element inside an `inert` subtree take the focus; browsers
// (and the app's webviews) don't. Behave like them, so tests notice focusing
// something behind a modal.
const focus = HTMLElement.prototype.focus;
HTMLElement.prototype.focus = function (this: HTMLElement, options?: FocusOptions) {
  if (this.closest("[inert]")) return;
  focus.call(this, options);
};

afterEach(() => {
  cleanup();
  // Reset any mocked Tauri IPC handlers between tests.
  clearMocks();
  // Undo vi.spyOn() stubs such as aimAt().
  vi.restoreAllMocks();
  // The display window's state is shared (a store): fresh for each test.
  resetDisplayWindow();
});
