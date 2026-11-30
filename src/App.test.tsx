import { render, screen } from "@testing-library/react";
import { mockIPC } from "@tauri-apps/api/mocks";
import { describe, expect, it } from "vitest";
import App from "./App";

describe("App", () => {
  it("renders the library and milonga panes", () => {
    mockIPC(() => "0.0.0");
    render(<App />);
    expect(screen.getByRole("heading", { name: "DJ Milongón" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Library" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Milonga" })).toBeInTheDocument();
  });

  it("shows the version reported by the Rust core", async () => {
    mockIPC((cmd) => (cmd === "app_version" ? "1.2.3" : undefined));
    render(<App />);
    expect(await screen.findByText("v1.2.3")).toBeInTheDocument();
  });
});
