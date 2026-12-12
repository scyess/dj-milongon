import { emit } from "@tauri-apps/api/event";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { SettingsDialog } from "../settings/SettingsDialog";
import { fakeBackend } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { AboutDialog, SOURCE_URL } from "./AboutDialog";

type Handlers = Parameters<typeof fakeBackend>[0];

function setup(handlers: Handlers = {}) {
  const user = userEvent.setup();
  const calls = fakeBackend({ app_version: () => "1.2.3", ...settingsHandlers(), ...handlers });
  render(
    <>
      <button type="button">Elsewhere</button>
      <SettingsDialog />
      <AboutDialog />
    </>,
  );
  return { user, calls };
}

/** The DJ chooses About DJ Milongón in the app's menu. */
const openFromMenu = () => act(() => emit("open-about"));
const dialog = () => screen.getByRole("dialog", { name: "DJ Milongón" });

describe("the About window", () => {
  it("opens from the menu with the version, the copyright, the notice and the source", async () => {
    setup();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    await openFromMenu();
    expect(await screen.findByText("Version 1.2.3")).toBeInTheDocument();
    expect(dialog()).toHaveTextContent("Copyright © 2026 Andrew Thalheimer");
    expect(dialog()).toHaveTextContent(
      "either version 3 of the License, or (at your option) any later version",
    );
    expect(dialog()).toHaveTextContent("WITHOUT ANY WARRANTY");
    expect(dialog()).toHaveTextContent(`Source code: ${SOURCE_URL}`);
    expect(screen.getByRole("button", { name: "Done" })).toHaveFocus();
  });

  it("shows the license in full, in a box the keyboard can scroll", async () => {
    setup();
    await openFromMenu();
    const license = screen.getByRole("region", { name: "GNU General Public License, version 3" });
    expect(license).toHaveAttribute("tabindex", "0");
    expect(license.textContent).toMatch(
      /^\s+GNU GENERAL PUBLIC LICENSE\n\s+Version 3, 29 June 2007/,
    );
    expect(license.textContent).toContain("END OF TERMS AND CONDITIONS");
    expect(license.textContent?.split("\n")).toHaveLength(675);
  });

  it("shows the fonts' notices and their license", async () => {
    setup();
    await openFromMenu();
    const fonts = screen.getByRole("region", { name: "Fonts: SIL Open Font License, version 1.1" });
    expect(fonts).toHaveAttribute("tabindex", "0");
    expect(fonts.textContent).toMatch(/^Lobster: Copyright 2010 The Lobster Project Authors/m);
    expect(fonts.textContent).toContain("SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007");
  });

  it("shows the libraries' notices and licenses", async () => {
    setup();
    await openFromMenu();
    const libraries = screen.getByRole("region", { name: "Open-source libraries" });
    expect(libraries).toHaveAttribute("tabindex", "0");
    expect(libraries.textContent).toMatch(/^ {2}symphonia \S+ \(MPL-2\.0/m);
    expect(libraries.textContent).toMatch(/^ {2}react \S+ \(MIT\)/m);
  });

  it("still opens if the version can't be read", async () => {
    setup({
      app_version: () => {
        throw new Error("no");
      },
    });
    await openFromMenu();
    expect(dialog()).toHaveTextContent("Copyright © 2026 Andrew Thalheimer");
    expect(screen.queryByText(/^Version/)).not.toBeInTheDocument();
  });

  it("closes with Done or Escape, giving the focus back, and makes what's behind it inert", async () => {
    const { user } = setup();
    const elsewhere = screen.getByRole("button", { name: "Elsewhere" });
    elsewhere.focus();
    await openFromMenu();
    expect(elsewhere.parentElement).toHaveAttribute("inert");
    await user.click(screen.getByRole("button", { name: "Done" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(elsewhere).toHaveFocus();
    expect(elsewhere.parentElement).not.toHaveAttribute("inert");

    await openFromMenu();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("over Settings, Escape closes only About, giving Settings the focus back", async () => {
    const { user } = setup();
    await act(() => emit("open-settings"));
    const done = screen.getByRole("button", { name: "Done" });
    expect(done).toHaveFocus();
    await openFromMenu();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog", { name: "DJ Milongón" })).not.toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Settings" })).toBeInTheDocument();
    expect(done).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});
