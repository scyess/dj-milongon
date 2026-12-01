import "@testing-library/jest-dom/vitest";
import { afterEach, vi } from "vitest";
import { cleanup } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";

afterEach(() => {
  cleanup();
  // Reset any mocked Tauri IPC handlers between tests.
  clearMocks();
  // Undo vi.spyOn() stubs such as mockLayout().
  vi.restoreAllMocks();
});
