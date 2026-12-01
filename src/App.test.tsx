import { render, screen } from "@testing-library/react";
import { mockIPC } from "@tauri-apps/api/mocks";
import { describe, expect, it, vi } from "vitest";
import App from "./App";

// Native drag and drop needs a real Tauri window; the pane's tests cover it.
vi.mock("./ipc/tracks", async (importOriginal) => ({
  ...(await importOriginal<typeof import("./ipc/tracks")>()),
  onFileDrop: async () => () => {},
}));

function mockBackend(version: string) {
  mockIPC((cmd) => {
    if (cmd === "app_version") return version;
    throw new Error(`unexpected command ${cmd}`);
  });
}

describe("App", () => {
  it("shows the milonga, ready for tracks", () => {
    mockBackend("0.0.0");
    render(<App />);
    expect(screen.getByRole("heading", { name: "DJ Milongón" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Milonga" })).toBeInTheDocument();
    expect(screen.getByText("Drag tracks or folders from Finder here.")).toBeInTheDocument();
  });

  it("shows the version reported by the Rust core", async () => {
    mockBackend("1.2.3");
    render(<App />);
    expect(await screen.findByText("v1.2.3")).toBeInTheDocument();
  });
});
