import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { DisplayLook } from "../ipc/bindings/DisplayLook";
import { LOOK } from "../test/display";
import { fakeBackend } from "../test/milonga";
import { DisplayLookPanel } from "./DisplayLookPanel";

type Handlers = Parameters<typeof fakeBackend>[0];

async function setup(handlers: Handlers = {}) {
  const user = userEvent.setup();
  const calls = fakeBackend({
    display_look: () => LOOK,
    display_set_look: ({ look }) => look,
    ...handlers,
  });
  render(<DisplayLookPanel />);
  await screen.findByRole("region", { name: "Display look" });
  const saved = () =>
    calls.filter((c) => c.cmd === "display_set_look").map((c) => c.args.look as DisplayLook);
  return { user, saved };
}

describe("the display look panel", () => {
  it("shows the current look", async () => {
    await setup();
    expect(screen.getByText("Plain dark")).toBeInTheDocument();
    expect(screen.getByLabelText("Font")).toHaveValue("Lobster");
    expect(screen.getByLabelText("Main color")).toHaveValue("#f4f1ea");
    expect(screen.getByLabelText("Highlight color")).toHaveValue("#e8b65c");
    expect(screen.queryByRole("button", { name: "Remove image" })).not.toBeInTheDocument();
  });

  it("changes the font and colors", async () => {
    const { user, saved } = await setup();
    await user.selectOptions(screen.getByLabelText("Font"), "Cinzel");
    await act(async () => {
      fireEvent.change(screen.getByLabelText("Main color"), { target: { value: "#ffffff" } });
    });
    await act(async () => {
      fireEvent.change(screen.getByLabelText("Highlight color"), { target: { value: "#ff0000" } });
    });
    expect(saved()).toEqual([
      { ...LOOK, font: "Cinzel" },
      { ...LOOK, font: "Cinzel", mainColor: "#ffffff" },
      { ...LOOK, font: "Cinzel", mainColor: "#ffffff", highlightColor: "#ff0000" },
    ]);
  });

  it("sends one change at a time, then only the newest of those made meanwhile", async () => {
    let reply: () => void = () => {};
    const { saved } = await setup({
      display_set_look: ({ look }) =>
        saved().length === 1 ? new Promise((resolve) => (reply = () => resolve(look))) : look,
    });
    const main = screen.getByLabelText("Main color");
    fireEvent.change(main, { target: { value: "#111111" } });
    fireEvent.change(main, { target: { value: "#222222" } });
    fireEvent.change(screen.getByLabelText("Highlight color"), { target: { value: "#ff0000" } });
    expect(main).toHaveValue("#222222");
    expect(saved()).toEqual([{ ...LOOK, mainColor: "#111111" }]);

    await act(async () => reply());
    expect(saved()).toEqual([
      { ...LOOK, mainColor: "#111111" },
      { ...LOOK, mainColor: "#222222", highlightColor: "#ff0000" },
    ]);
    expect(main).toHaveValue("#222222");
    expect(screen.getByLabelText("Highlight color")).toHaveValue("#ff0000");
  });

  it("goes back to the saved look if Rust refuses a change", async () => {
    const { user } = await setup({
      display_set_look: () => {
        throw new Error("“/x/notes.txt” is not an image file");
      },
    });
    await user.selectOptions(screen.getByLabelText("Font"), "Cinzel");
    expect(await screen.findByRole("status")).toHaveTextContent("is not an image file");
    expect(screen.getByLabelText("Font")).toHaveValue("Lobster");
  });

  it("chooses a background image, and removes it", async () => {
    const { user, saved } = await setup({
      "plugin:dialog|open": () => "/Users/dj/Pictures/salon.jpg",
    });
    await user.click(screen.getByRole("button", { name: "Choose image…" }));
    expect(await screen.findByText("salon.jpg")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Remove image" }));
    expect(screen.getByText("Plain dark")).toBeInTheDocument();
    expect(saved().map((look) => look.background)).toEqual(["/Users/dj/Pictures/salon.jpg", null]);
  });

  it("changes nothing if the image dialog is cancelled", async () => {
    const { user, saved } = await setup({ "plugin:dialog|open": () => null });
    await user.click(screen.getByRole("button", { name: "Choose image…" }));
    expect(saved()).toEqual([]);
  });

  it("shows what went wrong", async () => {
    const { user } = await setup({
      display_set_look: () => {
        throw new Error("“#zzz” is not a color (expected #rrggbb)");
      },
      "plugin:dialog|open": () => {
        throw new Error("no dialog");
      },
    });
    await user.selectOptions(screen.getByLabelText("Font"), "Cinzel");
    expect(await screen.findByRole("status")).toHaveTextContent("is not a color");
    await user.click(screen.getByRole("button", { name: "Choose image…" }));
    expect(await screen.findByRole("status")).toHaveTextContent("no dialog");
  });

  it("says so if the look can't be read", async () => {
    fakeBackend({
      display_look: () => {
        throw new Error("settings unreadable");
      },
    });
    render(<DisplayLookPanel />);
    expect(await screen.findByRole("status")).toHaveTextContent("settings unreadable");
  });
});
