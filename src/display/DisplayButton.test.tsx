import { emit } from "@tauri-apps/api/event";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { LOOK, SETUP } from "../test/display";
import { fakeBackend } from "../test/milonga";
import { DisplayButton } from "./DisplayButton";
import { DisplayPanel } from "./DisplayPanel";

/** The 🖥️ and the Display section, as App shows them, side by side. */
async function setup() {
  const user = userEvent.setup();
  const calls = fakeBackend({
    display_setup: () => SETUP,
    display_open: ({ screen }) => ({ ...SETUP, choice: screen, open: true }),
    display_close: () => null,
  });
  render(
    <>
      <DisplayButton />
      <DisplayPanel look={LOOK} milonga={1} onChange={async () => {}} />
    </>,
  );
  await screen.findAllByRole("option", { name: "Projector (1920×1080)" });
  const panelSelect = screen.getByLabelText("Display on");
  const screenIcon = () => screen.getByTitle(/^(Open|Close) display$/);
  return { user, calls, panelSelect, screenIcon };
}

describe("the 🖥️ by the milonga's name", () => {
  it("asks where, in step with the Display section, then opens the display", async () => {
    const { user, calls, panelSelect, screenIcon } = await setup();
    expect(screenIcon()).toHaveAccessibleName("Open display");
    await user.click(screenIcon());
    const dialog = within(screen.getByRole("dialog", { name: "Open display" }));
    const dialogSelect = dialog.getByLabelText("Display on");
    expect(dialogSelect).toHaveValue("Projector");

    // The same choice in both places.
    await user.selectOptions(dialogSelect, "In a window");
    expect(panelSelect).toHaveValue("");
    await user.click(dialog.getByRole("button", { name: "Open display" }));
    expect(calls.filter((c) => c.cmd === "display_open").map((c) => c.args)).toEqual([
      { screen: null },
    ]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    // Open: 🚫 over 🖥️, and the section's button says Close.
    expect(screenIcon()).toHaveAccessibleName("Close display");
    expect(screenIcon()).toHaveTextContent("🚫");
    expect(screen.getAllByRole("button", { name: "Close display" })).toHaveLength(2);

    // Closed from the section: the 🖥️ follows, and closes at once when open.
    const sectionButton = screen
      .getAllByRole("button", { name: "Close display" })
      .find((button) => button !== screenIcon());
    await user.click(sectionButton!);
    expect(screenIcon()).toHaveAccessibleName("Open display");
    expect(screenIcon()).not.toHaveTextContent("🚫");
  });

  it("follows the display closed from its own window, and closes it at once when open", async () => {
    const { user, calls, screenIcon } = await setup();
    await user.click(screenIcon());
    await user.click(
      within(screen.getByRole("dialog")).getByRole("button", { name: "Open display" }),
    );
    await waitFor(() => expect(screenIcon()).toHaveAccessibleName("Close display"));
    await user.click(screenIcon());
    expect(calls.filter((c) => c.cmd === "display_close")).toHaveLength(1);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    await user.click(screenIcon());
    await user.click(
      within(screen.getByRole("dialog")).getByRole("button", { name: "Open display" }),
    );
    await waitFor(() => expect(screenIcon()).toHaveAccessibleName("Close display"));
    await act(() => emit("display-open", false));
    expect(screenIcon()).toHaveAccessibleName("Open display");
  });

  it("opens nothing on Cancel or Escape, opens on Enter, and gives the focus back", async () => {
    const { user, calls, screenIcon } = await setup();
    const opened = () => calls.filter((c) => c.cmd === "display_open");
    await user.click(screenIcon());
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screenIcon()).toHaveFocus();
    await user.click(screenIcon());
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(opened()).toHaveLength(0);

    // Enter: the dialog opens with the focus on Open display.
    await user.click(screenIcon());
    await user.keyboard("{Enter}");
    await waitFor(() => expect(screenIcon()).toHaveAccessibleName("Close display"));
    expect(opened()).toHaveLength(1);
    expect(screenIcon()).toHaveFocus();
  });

  it("keeps the dialog open, saying why, when the display can't be opened", async () => {
    const user = userEvent.setup();
    fakeBackend({
      display_setup: () => SETUP,
      display_open: () => {
        throw "That monitor is gone";
      },
    });
    render(<DisplayButton />);
    const icon = await screen.findByRole("button", { name: "Open display" });
    await waitFor(() => expect(icon).toBeEnabled());
    await user.click(icon);
    const dialog = within(screen.getByRole("dialog"));
    await user.click(dialog.getByRole("button", { name: "Open display" }));
    expect(await dialog.findByText("That monitor is gone")).toBeInTheDocument();
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("keeps following Rust while any of its users is shown", async () => {
    fakeBackend({ display_setup: () => SETUP });
    const both = (panel: boolean) => (
      <>
        <DisplayButton />
        {panel && <DisplayPanel look={LOOK} milonga={1} onChange={async () => {}} />}
      </>
    );
    const view = render(both(true));
    const icon = await screen.findByTitle("Open display");
    await waitFor(() => expect(icon).toBeEnabled());
    // The Display section goes (another tab open): the 🖥️ still hears Rust.
    view.rerender(both(false));
    await act(() => emit("display-open", true));
    expect(icon).toHaveAccessibleName("Close display");
  });
});
