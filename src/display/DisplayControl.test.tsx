import { emit } from "@tauri-apps/api/event";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { SETUP } from "../test/display";
import { fakeBackend } from "../test/milonga";
import { DisplayControl } from "./DisplayControl";

type Handlers = Parameters<typeof fakeBackend>[0];

async function setup(handlers: Handlers = {}) {
  const user = userEvent.setup();
  const calls = fakeBackend({
    display_setup: () => SETUP,
    display_open: ({ screen }) => ({ ...SETUP, choice: screen, open: true }),
    display_close: () => null,
    ...handlers,
  });
  render(<DisplayControl />);
  const select = await screen.findByRole("combobox", { name: "Display on" });
  await screen.findByRole("option", { name: "Projector (1920×1080)" });
  return { user, calls, select };
}

const button = (name: string) => screen.getByRole("button", { name });
const sent = (calls: Awaited<ReturnType<typeof setup>>["calls"], cmd: string) =>
  calls.filter((c) => c.cmd === cmd).map((c) => c.args);

describe("the Display control", () => {
  it("lists the monitors, offers the projector, and opens the display there", async () => {
    const { user, calls, select } = await setup();
    expect(
      screen.getByRole("option", { name: "Built-in Retina Display (1512×982), this screen" }),
    ).toBeInTheDocument();
    expect(select).toHaveValue("Projector");

    await user.click(button("Open display"));
    expect(sent(calls, "display_open")).toEqual([{ screen: "Projector" }]);
    expect(button("Close display")).toBeInTheDocument();
    expect(select).toBeDisabled();

    await user.click(button("Close display"));
    expect(sent(calls, "display_close")).toHaveLength(1);
    expect(button("Open display")).toBeInTheDocument();
  });

  it("can open the display in a window", async () => {
    const { user, calls, select } = await setup();
    await user.selectOptions(select, "In a window");
    await user.click(button("Open display"));
    expect(sent(calls, "display_open")).toEqual([{ screen: null }]);
  });

  it("follows the display window being closed directly", async () => {
    await setup({ display_setup: () => ({ ...SETUP, open: true }) });
    expect(button("Close display")).toBeInTheDocument();
    await act(() => emit("display-open", false));
    expect(button("Open display")).toBeInTheDocument();
  });

  it("refreshes the monitors when the list is opened, keeping the choice while it's there", async () => {
    let screens = SETUP.screens;
    const { user, select } = await setup({
      display_setup: () => ({ ...SETUP, screens, choice: null }),
    });
    await user.selectOptions(select, "Built-in Retina Display");

    select.blur();
    screens = [...SETUP.screens, { name: "TV", width: 3840, height: 2160, main: false }];
    await act(async () => select.focus());
    expect(await screen.findByRole("option", { name: "TV (3840×2160)" })).toBeInTheDocument();
    expect(select).toHaveValue("Built-in Retina Display");

    // The chosen monitor is unplugged: back to what Rust offers.
    select.blur();
    screens = [SETUP.screens[1]];
    await act(async () => select.focus());
    expect(select).toHaveValue("");
  });

  it("shows why the display couldn't open", async () => {
    const { user } = await setup({
      display_open: () => {
        throw new Error("Projector is not connected");
      },
    });
    await user.click(button("Open display"));
    expect(await screen.findByRole("status")).toHaveTextContent("Projector is not connected");
  });

  it("shows why the monitors couldn't be listed", async () => {
    fakeBackend({
      display_setup: () => {
        throw new Error("no monitors");
      },
    });
    render(<DisplayControl />);
    expect(await screen.findByRole("status")).toHaveTextContent("no monitors");
    expect(button("Open display")).toBeDisabled();
  });
});
