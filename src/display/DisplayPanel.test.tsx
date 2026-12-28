import { emit } from "@tauri-apps/api/event";
import { mockConvertFileSrc } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { DisplayLook } from "../ipc/bindings/DisplayLook";
import type { DisplaySetup } from "../ipc/bindings/DisplaySetup";
import { FONTS, LOOK, SETUP } from "../test/display";
import { fakeBackend } from "../test/milonga";
import { DisplayPanel } from "./DisplayPanel";

type Handlers = Parameters<typeof fakeBackend>[0];

/**
 * Renders the section the way App does: `onChange` stands in for the
 * milonga store's edit, which Rust answers with the new look.
 */
async function setup(handlers: Handlers = {}, look: DisplayLook | null = LOOK) {
  const user = userEvent.setup();
  const calls = fakeBackend({
    display_setup: () => SETUP,
    display_open: ({ screen }) => ({ ...SETUP, choice: screen, open: true }),
    display_close: () => null,
    system_fonts: () => FONTS,
    ...handlers,
  });
  const onChange = vi.fn<(look: DisplayLook, milonga: number) => Promise<void>>(async (next) => {
    view.rerender(<DisplayPanel look={next} milonga={1} onChange={onChange} />);
  });
  const view = render(<DisplayPanel look={look} milonga={1} onChange={onChange} />);
  const select = await screen.findByLabelText("Display on");
  await screen.findByRole("option", { name: "Projector (1920×1080)" });
  const saved = () => onChange.mock.calls.map(([next]) => next);
  return { user, calls, select, onChange, saved, rerender: view.rerender };
}

const button = (name: string) => screen.getByRole("button", { name });
const sent = (calls: Awaited<ReturnType<typeof setup>>["calls"], cmd: string) =>
  calls.filter((c) => c.cmd === cmd).map((c) => c.args);

describe("opening the display", () => {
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
    // As Rust says: open, until the display window closes itself.
    let open = true;
    await setup({ display_setup: () => ({ ...SETUP, open }) });
    expect(button("Close display")).toBeInTheDocument();
    open = false;
    await act(() => emit("display-open", false));
    expect(button("Open display")).toBeInTheDocument();
  });

  it('keeps the DJ\'s choice, "In a window" too, through a refresh', async () => {
    const { user, calls, select } = await setup();
    await user.selectOptions(select, "In a window");
    const asked = sent(calls, "display_setup").length;
    fireEvent.pointerEnter(select);
    await waitFor(() => expect(sent(calls, "display_setup").length).toBeGreaterThan(asked));
    expect(select).toHaveValue("");
  });

  it("offers the projector once it's plugged in, until the DJ chooses", async () => {
    // Started with the built-in screen only: Rust offers "In a window".
    let setupNow: DisplaySetup = { ...SETUP, screens: [SETUP.screens[0]], choice: null };
    fakeBackend({ display_setup: () => setupNow });
    render(<DisplayPanel look={LOOK} milonga={1} onChange={async () => {}} />);
    const select = await screen.findByLabelText("Display on");
    await waitFor(() => expect(select).toHaveValue(""));
    // The remembered projector, plugged in: Rust offers it.
    setupNow = SETUP;
    fireEvent.pointerEnter(select);
    await waitFor(() => expect(select).toHaveValue("Projector"));
  });

  it("isn't closed by a late answer to a refresh", async () => {
    // The answer to a refresh, held back until after the display opened.
    let hold: ((setup: DisplaySetup) => void) | null = null;
    let holding = false;
    const { user } = await setup({
      display_setup: () =>
        holding ? new Promise<DisplaySetup>((resolve) => (hold = resolve)) : SETUP,
    });
    holding = true;
    fireEvent.pointerEnter(screen.getByLabelText("Display on"));
    holding = false;
    await user.click(button("Open display"));
    expect(button("Close display")).toBeInTheDocument();
    await act(async () => hold?.({ ...SETUP, open: false }));
    expect(button("Close display")).toBeInTheDocument();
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

  it("lists a monitor plugged in since, as soon as the pointer reaches the list", async () => {
    // A native menu takes its options as it opens: on focus is too late.
    let screens = SETUP.screens;
    const { select } = await setup({ display_setup: () => ({ ...SETUP, screens }) });
    screens = [...SETUP.screens, { name: "LG Ultra HD", width: 2560, height: 1440, main: false }];
    fireEvent.pointerEnter(select);
    expect(
      await screen.findByRole("option", { name: "LG Ultra HD (2560×1440)" }),
    ).toBeInTheDocument();
    expect(select).toHaveValue("Projector"); // the choice stays
  });

  it("lists the monitors again once the display closes, from here or from its own window", async () => {
    let screens = SETUP.screens;
    const { user } = await setup({ display_setup: () => ({ ...SETUP, screens }) });
    await user.click(button("Open display"));
    // Plugged in while the display was open (its list locked).
    screens = [...SETUP.screens, { name: "LG Ultra HD", width: 2560, height: 1440, main: false }];
    await user.click(button("Close display"));
    // Rust says the display window closed (as it does when it's destroyed,
    // from here or from its own window).
    await act(() => emit("display-open", false));
    expect(
      await screen.findByRole("option", { name: "LG Ultra HD (2560×1440)" }),
    ).toBeInTheDocument();
  });

  it("shows why the display couldn't open", async () => {
    const { user } = await setup({
      display_open: () => {
        throw new Error("Projector is not connected");
      },
    });
    await user.click(button("Open display"));
    expect(await screen.findByText(/Projector is not connected/)).toHaveAttribute("role", "status");
  });

  it("shows why the monitors couldn't be listed", async () => {
    fakeBackend({
      display_setup: () => {
        throw new Error("no monitors");
      },
    });
    render(<DisplayPanel look={null} milonga={1} onChange={async () => {}} />);
    expect(await screen.findByText(/no monitors/)).toHaveAttribute("role", "status");
    expect(button("Open display")).toBeDisabled();
    expect(screen.queryByLabelText("Font")).not.toBeInTheDocument();
  });
});

/** The preview, and the display's screen in it (where the look is set). */
const preview = (name = "Display preview, no background image") =>
  screen.getByRole("img", { name });
const previewScreen = (name?: string) => preview(name).firstElementChild as HTMLElement;

describe("the display's look", () => {
  it("shows the milonga's look", async () => {
    await setup();
    expect(previewScreen().style.getPropertyValue("--display-bg")).toBe("#0b0b0f");
    expect(screen.getByText("No background image")).toBeInTheDocument();
    expect(screen.getByLabelText("Font")).toHaveValue("Lobster");
    expect(screen.getByLabelText("Background Color")).toHaveValue("#0b0b0f");
    expect(screen.getByLabelText("Main Text Color")).toHaveValue("#f4f1ea");
    expect(screen.getByLabelText("Highlight Color")).toHaveValue("#e8b65c");
    expect(screen.queryByRole("button", { name: "Remove image" })).not.toBeInTheDocument();
  });

  it("previews the display with an example tanda, or cortina, shaped as its monitor", async () => {
    const { user, select } = await setup();
    // On the projector, 1920×1080; the example tanda, its second track playing.
    expect(preview()).toHaveStyle({ aspectRatio: "1920 / 1080" });
    expect(preview()).toHaveTextContent("Tango Orchestra");
    expect(preview()).toHaveTextContent("1.First Tango▶Second Tango3.Third Tango4.Fourth Tango");
    expect(previewScreen().querySelector(".current")).toHaveTextContent("Second Tango");
    expect(button("Tanda")).toHaveAttribute("aria-pressed", "true");

    await user.click(button("Cortina"));
    expect(button("Cortina")).toHaveAttribute("aria-pressed", "true");
    expect(preview()).toHaveTextContent("Cortina");
    expect(preview()).toHaveTextContent("Cortina Title");
    expect(preview()).not.toHaveTextContent("First Tango");

    // The laptop's screen; in a window, 16:9.
    await user.selectOptions(select, "Built-in Retina Display (1512×982), this screen");
    expect(preview()).toHaveStyle({ aspectRatio: "1512 / 982" });
    await user.selectOptions(select, "In a window");
    expect(preview()).toHaveStyle({ aspectRatio: "16 / 9" });
  });

  it("changes the font and colors", async () => {
    const { user, saved } = await setup();
    await user.selectOptions(screen.getByLabelText("Font"), "Cinzel");
    const pick = async (label: string, value: string) =>
      act(async () => {
        fireEvent.change(screen.getByLabelText(label), { target: { value } });
      });
    await pick("Main Text Color", "#ffffff");
    await pick("Highlight Color", "#ff0000");
    await pick("Background Color", "#000000");
    expect(saved()).toEqual([
      { ...LOOK, font: "Cinzel" },
      { ...LOOK, font: "Cinzel", textColor: "#ffffff" },
      { ...LOOK, font: "Cinzel", textColor: "#ffffff", highlightColor: "#ff0000" },
      {
        ...LOOK,
        font: "Cinzel",
        textColor: "#ffffff",
        highlightColor: "#ff0000",
        backgroundColor: "#000000",
      },
    ]);
  });

  it("sends one change at a time, then only the newest of those made meanwhile", async () => {
    const { onChange, saved, rerender } = await setup();
    let finish: () => void = () => {};
    onChange.mockImplementationOnce(
      (next) =>
        new Promise<void>((resolve) => {
          finish = () => {
            rerender(<DisplayPanel look={next} milonga={1} onChange={onChange} />);
            resolve();
          };
        }),
    );
    const text = screen.getByLabelText("Main Text Color");
    fireEvent.change(text, { target: { value: "#111111" } });
    fireEvent.change(text, { target: { value: "#222222" } });
    fireEvent.change(screen.getByLabelText("Highlight Color"), { target: { value: "#ff0000" } });
    expect(text).toHaveValue("#222222");
    expect(saved()).toEqual([{ ...LOOK, textColor: "#111111" }]);

    await act(async () => finish());
    expect(saved()).toEqual([
      { ...LOOK, textColor: "#111111" },
      { ...LOOK, textColor: "#222222", highlightColor: "#ff0000" },
    ]);
    expect(text).toHaveValue("#222222");
    expect(screen.getByLabelText("Highlight Color")).toHaveValue("#ff0000");
  });

  it("doesn't carry a change into the next milonga", async () => {
    const { onChange, rerender } = await setup();
    let finish: () => void = () => {};
    onChange.mockImplementationOnce(() => new Promise<void>((resolve) => (finish = resolve)));
    const text = screen.getByLabelText("Main Text Color");
    fireEvent.change(text, { target: { value: "#111111" } });
    fireEvent.change(text, { target: { value: "#222222" } });

    // Another milonga opens while the first change is on its way.
    const other = { ...LOOK, font: "Cinzel" };
    rerender(<DisplayPanel look={other} milonga={2} onChange={onChange} />);
    // Like the store: a change for milonga 1 is dropped, so nothing re-renders.
    onChange.mockImplementation(async () => {});
    expect(screen.getByLabelText("Font")).toHaveValue("Cinzel");
    expect(text).toHaveValue(LOOK.textColor);

    await act(async () => finish());
    // The waiting change still names the milonga it was made in, so the
    // store drops it.
    expect(onChange.mock.calls.map(([, milonga]) => milonga)).toEqual([1, 1]);
    expect(text).toHaveValue(LOOK.textColor);
  });

  it("offers the bundled fonts, then the installed ones, other alphabets last", async () => {
    const { user, saved } = await setup();
    const font = screen.getByLabelText("Font");
    const groups = await waitFor(() => {
      const found = [...font.querySelectorAll("optgroup")];
      expect(found).toHaveLength(3);
      return found;
    });
    expect(groups.map((group) => group.label)).toEqual([
      "Included with DJ Milongón",
      "On This Computer",
      "Other Alphabets and Symbols",
    ]);
    const names = (group: Element) => [...group.querySelectorAll("option")].map((o) => o.value);
    expect(names(groups[0])).toContain("Lobster");
    expect(names(groups[1])).toEqual(FONTS.latin);
    expect(names(groups[2])).toEqual(FONTS.other);

    await user.selectOptions(font, "Didot");
    expect(saved().map((look) => look.font)).toEqual(["Didot"]);
    const layer = previewScreen("Display preview, no background image");
    expect(layer.style.getPropertyValue("--display-font")).toBe('"Didot", "Lobster", cursive');
  });

  it("keeps a font this computer doesn't have, marked", async () => {
    await setup({}, { ...LOOK, font: "Futura" });
    expect(
      await screen.findByRole("option", { name: "Futura (not on this computer)" }),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Font")).toHaveValue("Futura");
  });

  it("offers the bundled fonts if the installed ones can't be listed, calling none missing", async () => {
    const { calls } = await setup({ system_fonts: () => null }, { ...LOOK, font: "Didot" });
    await waitFor(() => expect(sent(calls, "system_fonts")).toHaveLength(1));
    await act(async () => {});
    const font = screen.getByLabelText("Font");
    expect(font.querySelectorAll("optgroup")).toHaveLength(1);
    expect(screen.getByRole("option", { name: "Didot" })).toBeInTheDocument();
    expect(font).toHaveValue("Didot");
  });

  it("goes back to the milonga's look if Rust refuses a change", async () => {
    const { user, onChange } = await setup();
    // The store shows the error itself and keeps the milonga as it was.
    onChange.mockImplementationOnce(async () => {});
    await user.selectOptions(screen.getByLabelText("Font"), "Cinzel");
    expect(screen.getByLabelText("Font")).toHaveValue("Lobster");
  });

  it("chooses a background image, shows it, and removes it", async () => {
    const { user, saved } = await setup({
      "plugin:dialog|open": () => "/Users/dj/Pictures/salon.jpg",
    });
    mockConvertFileSrc("macos");
    await user.click(button("Choose image…"));
    expect(await screen.findByText("salon.jpg")).toBeInTheDocument();
    const layer = () => previewScreen("Display preview, background: salon.jpg");
    expect(layer().style.getPropertyValue("--display-image")).toBe(
      'url("asset://localhost/%2FUsers%2Fdj%2FPictures%2Fsalon.jpg")',
    );
    expect(layer().style.getPropertyValue("--display-image-opacity")).toBe("1");

    // The fade slider appears with an image, and fades the preview too.
    await act(async () => {
      fireEvent.change(screen.getByLabelText("Image Fade"), { target: { value: "40" } });
    });
    expect(screen.getByText("40%")).toBeInTheDocument();
    expect(layer().style.getPropertyValue("--display-image-opacity")).toBe("0.6");

    await user.click(button("Remove image"));
    expect(screen.getByText("No background image")).toBeInTheDocument();
    expect(screen.queryByLabelText("Image Fade")).not.toBeInTheDocument();
    expect(saved().map(({ image, imageFade }) => [image, imageFade])).toEqual([
      ["/Users/dj/Pictures/salon.jpg", 0],
      ["/Users/dj/Pictures/salon.jpg", 40],
      [null, 0],
    ]);
  });

  it("shows or leaves out the next tanda, in the preview too", async () => {
    const { user, saved } = await setup();
    const next = () => previewScreen().querySelector(".display-next");
    const shown = screen.getByRole("checkbox", { name: "Show Next Tanda" });
    expect(shown).toBeChecked();
    expect(next()).toHaveTextContent("Next Tanda");
    await user.click(shown);
    expect(saved().map((look) => look.showNextTanda)).toEqual([false]);
    expect(next()).toBeEmptyDOMElement();
  });

  it("sizes the text, what's playing and the corners, in the preview too", async () => {
    const { saved } = await setup();
    const layer = () => previewScreen("Display preview, no background image");
    expect(layer().style.getPropertyValue("--display-main-size")).toBe("1");
    await act(async () => {
      fireEvent.change(screen.getByLabelText("Main Text Size"), { target: { value: "130" } });
    });
    await act(async () => {
      fireEvent.change(screen.getByLabelText("Previous / Next Size"), { target: { value: "60" } });
    });
    expect(screen.getByText("130%")).toBeInTheDocument();
    expect(screen.getByText("60%")).toBeInTheDocument();
    expect(layer().style.getPropertyValue("--display-main-size")).toBe("1.3");
    expect(layer().style.getPropertyValue("--display-corner-size")).toBe("0.6");
    expect(
      saved().map(({ mainTextSize, cornerTextSize }) => [mainTextSize, cornerTextSize]),
    ).toEqual([
      [130, 100],
      [130, 60],
    ]);
  });

  it("changes nothing if the image dialog is cancelled, and says why it failed", async () => {
    let answer: () => string | null = () => null;
    const { user, saved } = await setup({ "plugin:dialog|open": () => answer() });
    await user.click(button("Choose image…"));
    expect(saved()).toEqual([]);

    answer = () => {
      throw new Error("no dialog");
    };
    await user.click(button("Choose image…"));
    expect(await screen.findByText(/no dialog/)).toHaveAttribute("role", "status");
  });
});
