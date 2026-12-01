import "@testing-library/jest-dom/vitest";
import { afterEach, vi } from "vitest";
import { cleanup } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";

// jsdom does no layout, so it has no elementFromPoint. Define one that finds
// nothing; tests that need a drop target stub it (see aimAt in ./milonga.ts).
if (!document.elementFromPoint) {
  document.elementFromPoint = () => null;
}

afterEach(() => {
  cleanup();
  // Reset any mocked Tauri IPC handlers between tests.
  clearMocks();
  // Undo vi.spyOn() stubs such as aimAt().
  vi.restoreAllMocks();
});
