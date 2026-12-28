import { emit } from "@tauri-apps/api/event";
import { mockConvertFileSrc } from "@tauri-apps/api/mocks";
import { act, createEvent, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { DisplayView } from "../ipc/bindings/DisplayView";
import type { TandaInfo } from "../ipc/bindings/TandaInfo";
import { LOOK } from "../test/display";
import displayCapability from "../../src-tauri/capabilities/display.json";
import { fakeBackend } from "../test/milonga";
import { DisplayApp, DOUBLE_CLICK_GRACE_MS, SETTLE_MS } from "./DisplayApp";

const info = (orchestra: string, more: Partial<TandaInfo> = {}): TandaInfo => ({
  orchestra,
  singer: null,
  years: null,
  genre: "Tango",
  style: "Traditional",
  ...more,
});

const diSarli: DisplayView = {
  kind: "tanda",
  info: info("Carlos Di Sarli", { singer: "Roberto Rufino", years: "1940 – 1941" }),
  tracks: [
    { title: "Bahía Blanca", orchestra: null },
    { title: "Champagne tango", orchestra: "Juan D'Arienzo" },
    { title: "Corazón", orchestra: null },
  ],
  current: 1,
  previous: info("Osvaldo Pugliese", { genre: "Vals" }),
  next: info("Juan D'Arienzo", { genre: "Milonga" }),
};

const cortina: DisplayView = {
  kind: "cortina",
  title: "Fly me to the moon",
  artist: "Frank Sinatra",
  previous: info("Carlos Di Sarli", { singer: "Roberto Rufino" }),
  next: info("Juan D'Arienzo", { genre: "Milonga", years: "1937" }),
};

type Handlers = Parameters<typeof fakeBackend>[0];

/**
 * The commands the display window may call: its capability allows only
 * these (as `allow-<command>`), and Tauri refuses any other. Events aren't
 * in `calls`: the fake backend handles them itself, so this wouldn't notice
 * the page sending one (which `display.json` doesn't allow either).
 */
const ALLOWED = displayCapability.permissions
  .filter((p) => p.startsWith("allow-"))
  .map((p) => p.slice("allow-".length).replace(/-/g, "_"));

/** The last test's calls, checked against `ALLOWED` after it. */
let calls: ReturnType<typeof fakeBackend> = [];

afterEach(() => {
  expect(calls.map((c) => c.cmd).filter((cmd) => !ALLOWED.includes(cmd))).toEqual([]);
  calls = [];
  vi.restoreAllMocks();
});

function setup(initial: DisplayView, handlers: Handlers = {}) {
  calls = fakeBackend({
    display_view: () => initial,
    display_look: () => LOOK,
    display_is_fullscreen: () => true,
    ...handlers,
  });
  render(<DisplayApp />);
  return calls;
}

/** Rust says the display changed. */
const rustSends = (view: DisplayView) => act(() => emit("display", view));

describe("the display window", () => {
  it("shows the playing tanda, its tracks and the tandas around it", async () => {
    setup(diSarli);
    const now = within(await screen.findByRole("region", { name: "Now playing" }));
    expect(now.getByRole("heading", { name: "Carlos Di Sarli" })).toBeInTheDocument();
    expect(now.getByText("Roberto Rufino")).toBeInTheDocument();
    expect(now.getByText("1940 – 1941 · Traditional · Tango")).toBeInTheDocument();

    const tracks = now.getAllByRole("listitem");
    // Only the playing track stands out (those played before it aren't dimmed).
    expect(tracks.map((t) => t.className)).toEqual(["", "current", ""]);
    expect(tracks[1]).toHaveAttribute("aria-current", "true");
    // The playing track's number becomes ▶; its own orchestra goes under it.
    expect(tracks[1]).toHaveTextContent("▶" + "Champagne tango" + "Juan D'Arienzo");
    expect(tracks[0]).toHaveTextContent(/^1\.Bahía Blanca$/);
    expect(tracks[2]).toHaveTextContent(/^3\.Corazón$/);
    // Three tracks: one per line.
    expect(now.getByRole("list")).toHaveStyle({ "--rows": "3" });

    expect(screen.getByRole("region", { name: "Previous Tanda" })).toHaveTextContent(
      "Osvaldo Pugliese · Traditional · Vals",
    );
    expect(screen.getByRole("region", { name: "Next Tanda" })).toHaveTextContent(
      "Juan D'Arienzo · Traditional · Milonga",
    );
  });

  it("lists four tracks or more in two columns", async () => {
    const tracks = ["Uno", "Dos", "Tres", "Cuatro"].map((title) => ({ title, orchestra: null }));
    setup({ ...diSarli, tracks, current: 0 });
    const now = within(await screen.findByRole("region", { name: "Now playing" }));
    const list = now.getByRole("list");
    expect(list).toHaveStyle({ "--rows": "2" });
    expect(now.getAllByRole("listitem")).toHaveLength(4);
  });

  it("lists no tracks for an empty tanda", async () => {
    setup({ ...diSarli, tracks: [], current: null });
    const now = within(await screen.findByRole("region", { name: "Now playing" }));
    expect(now.getByRole("heading", { name: "Carlos Di Sarli" })).toBeInTheDocument();
    expect(now.queryByRole("list")).not.toBeInTheDocument();
  });

  it("shows the cortina and the tandas around it, as during a tanda", async () => {
    setup(diSarli);
    await screen.findByRole("region", { name: "Now playing" });
    await rustSends(cortina);

    const now = within(screen.getByRole("region", { name: "Cortina" }));
    expect(now.getByRole("heading", { name: "Cortina" })).toBeInTheDocument();
    // The title as tagged: the app adds nothing to it.
    expect(now.getByText("Fly me to the moon")).toHaveClass("display-cortina-title");
    expect(now.getByText("Frank Sinatra")).toHaveClass("display-cortina-artist");
    expect(screen.getByRole("region", { name: "Previous Tanda" })).toHaveTextContent(
      "Carlos Di Sarli · Roberto Rufino · Traditional · Tango",
    );
    expect(screen.getByRole("region", { name: "Next Tanda" })).toHaveTextContent(
      "Juan D'Arienzo · 1937 · Traditional · Milonga",
    );
  });

  it("leaves out what isn't there", async () => {
    setup({
      kind: "tanda",
      info: { orchestra: null, singer: null, years: null, genre: null, style: null },
      tracks: [{ title: "Untagged", orchestra: null }],
      current: null,
      previous: null,
      next: null,
    });
    expect(await screen.findByText("Untagged")).not.toHaveClass("current");
    expect(screen.queryByRole("heading")).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Next Tanda" })).not.toBeInTheDocument();

    await rustSends({
      kind: "cortina",
      title: "Silence",
      artist: null,
      previous: null,
      next: null,
    });
    const now = screen.getByRole("region", { name: "Cortina" });
    expect(now).toHaveTextContent(/^CortinaSilence$/);
    expect(now.querySelector(".display-cortina-artist")).toBeNull();
    expect(screen.queryByRole("region", { name: "Previous Tanda" })).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Next Tanda" })).not.toBeInTheDocument();
  });

  it("is blank when nothing is playing", async () => {
    setup(diSarli);
    await screen.findByRole("region", { name: "Now playing" });
    await rustSends({ kind: "idle" });
    expect(screen.getByRole("main")).toBeEmptyDOMElement();
  });

  it("keeps what Rust sent if it arrives before the answer to its question", async () => {
    let answer: (view: DisplayView) => void = () => {};
    setup(diSarli, {
      display_view: () => new Promise<DisplayView>((resolve) => (answer = resolve)),
    });
    await rustSends(cortina);
    await act(async () => answer({ kind: "idle" }));
    expect(screen.getByRole("region", { name: "Cortina" })).toBeInTheDocument();
  });

  it("leaves out the next tanda when the look in use says to", async () => {
    setup(diSarli);
    expect(await screen.findByRole("region", { name: "Next Tanda" })).toBeInTheDocument();
    await act(() => emit("display-look", { ...LOOK, showNextTanda: false }));
    expect(screen.queryByRole("region", { name: "Next Tanda" })).not.toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Previous Tanda" })).toBeInTheDocument();
  });

  it("uses the DJ's look, and follows changes to it", async () => {
    mockConvertFileSrc("macos");
    setup(diSarli);
    const main = screen.getByRole("main");
    await waitForStyle(main, "--display-font", '"Lobster", cursive');
    expect(main).toHaveStyle({
      "--display-text": "#f4f1ea",
      "--display-accent": "#e8b65c",
      "--display-image": "none",
    });

    await act(() =>
      emit("display-look", {
        image: "/pictures/floor.jpg",
        imageFade: 25,
        backgroundColor: "#ffffff",
        font: "Cinzel",
        textColor: "#000000",
        highlightColor: "#ff0000",
      }),
    );
    expect(main.style.getPropertyValue("--display-font")).toContain("Cinzel");
    expect(main).toHaveStyle({
      "--display-text": "#000000",
      "--display-accent": "#ff0000",
      "--display-bg": "#ffffff",
      "--display-image-opacity": "0.75",
    });
    expect(main.style.getPropertyValue("--display-image")).toBe(
      'url("asset://localhost/%2Fpictures%2Ffloor.jpg")',
    );
  });

  it("offers a Full screen button only when it isn't full screen", async () => {
    const user = userEvent.setup();
    let fullscreen = false;
    const calls = setup(diSarli, {
      display_is_fullscreen: () => fullscreen,
      display_fullscreen: () => {
        fullscreen = true;
        return null;
      },
    });
    const button = await screen.findByRole("button", { name: "Full screen" });
    expect(screen.getByRole("main")).toHaveClass("windowed");

    await user.click(button);
    expect(calls.some((c) => c.cmd === "display_fullscreen")).toBe(true);
    // Going full screen resizes the window, which checks again.
    await act(async () => fireEvent(window, new Event("resize")));
    expect(screen.queryByRole("button", { name: "Full screen" })).not.toBeInTheDocument();
    expect(screen.getByRole("main")).not.toHaveClass("windowed");
  });

  it("leaves full screen on Esc", async () => {
    const user = userEvent.setup();
    let fullscreen = true;
    const calls = setup(diSarli, {
      display_is_fullscreen: () => fullscreen,
      display_leave_fullscreen: () => {
        fullscreen = false;
        return null;
      },
    });
    await screen.findByRole("region", { name: "Now playing" });
    await act(async () => {});

    await user.keyboard("{Escape}");
    expect(calls.filter((c) => c.cmd === "display_leave_fullscreen")).toHaveLength(1);
    await act(async () => fireEvent(window, new Event("resize")));
    expect(screen.getByRole("button", { name: "Full screen" })).toBeInTheDocument();

    // Out of full screen, Esc does nothing.
    await user.keyboard("{Escape}");
    expect(calls.filter((c) => c.cmd === "display_leave_fullscreen")).toHaveLength(1);
  });

  it("switches between full screen and a window on a double-click anywhere", async () => {
    let clock = 0;
    vi.spyOn(Date, "now").mockImplementation(() => clock);
    const user = userEvent.setup();
    let fullscreen = true;
    const calls = setup(diSarli, {
      display_is_fullscreen: () => fullscreen,
      display_leave_fullscreen: () => {
        fullscreen = false;
        return null;
      },
      display_fullscreen: () => {
        fullscreen = true;
        return null;
      },
    });
    await screen.findByRole("region", { name: "Now playing" });
    await act(async () => {});
    const leaving = () => calls.filter((c) => c.cmd === "display_leave_fullscreen");
    const entering = () => calls.filter((c) => c.cmd === "display_fullscreen");

    clock = DOUBLE_CLICK_GRACE_MS;
    await user.dblClick(screen.getByText("Bahía Blanca"));
    expect(leaving()).toHaveLength(1);
    await act(async () => fireEvent(window, new Event("resize")));
    expect(screen.getByRole("button", { name: "Full screen" })).toBeInTheDocument();

    // In a window: just after leaving, a double-click does nothing; later,
    // it goes back to full screen.
    fireEvent.dblClick(screen.getByRole("main"));
    expect(entering()).toHaveLength(0);
    clock += DOUBLE_CLICK_GRACE_MS;
    fireEvent.dblClick(screen.getByRole("main"));
    expect(entering()).toHaveLength(1);
    await act(async () => fireEvent(window, new Event("resize")));
    expect(screen.queryByRole("button", { name: "Full screen" })).not.toBeInTheDocument();

    // Out again, then the Full screen button double-clicked: its clicks
    // each press it (asking twice is harmless); the double-click itself
    // neither asks again nor takes it back out.
    clock += DOUBLE_CLICK_GRACE_MS;
    fireEvent.dblClick(screen.getByRole("main"));
    expect(leaving()).toHaveLength(2);
    await act(async () => fireEvent(window, new Event("resize")));
    clock += DOUBLE_CLICK_GRACE_MS;
    await user.dblClick(screen.getByRole("button", { name: "Full screen" }));
    expect(entering()).toHaveLength(3);
    await act(async () => fireEvent(window, new Event("resize")));
    expect(screen.queryByRole("button", { name: "Full screen" })).not.toBeInTheDocument();
    fireEvent.dblClick(screen.getByRole("main"));
    expect(leaving()).toHaveLength(2);
    // Later, a double-click on empty space does.
    clock += DOUBLE_CLICK_GRACE_MS;
    fireEvent.dblClick(screen.getByRole("main"));
    expect(leaving()).toHaveLength(3);
  });

  it("neither switches nor leaves before it knows whether it's full screen", async () => {
    const calls = setup(diSarli, { display_is_fullscreen: () => new Promise(() => {}) });
    await screen.findByRole("region", { name: "Now playing" });
    fireEvent.dblClick(screen.getByRole("main"));
    fireEvent.keyDown(window, { key: "Escape" });
    expect(calls.some((c) => c.cmd === "display_fullscreen")).toBe(false);
    expect(calls.some((c) => c.cmd === "display_leave_fullscreen")).toBe(false);
  });

  it("ignores other keys, and Esc held down", async () => {
    const calls = setup(diSarli);
    await screen.findByRole("region", { name: "Now playing" });
    await act(async () => {});
    fireEvent.keyDown(window, { key: "Enter" });
    fireEvent.keyDown(window, { key: "Escape", repeat: true });
    expect(calls.some((c) => c.cmd === "display_leave_fullscreen")).toBe(false);
  });

  it("keeps Esc from the system, so macOS doesn't leave full screen as well", async () => {
    setup(diSarli);
    await screen.findByRole("region", { name: "Now playing" });
    await act(async () => {});
    const esc = createEvent.keyDown(window, { key: "Escape" });
    fireEvent(window, esc);
    expect(esc.defaultPrevented).toBe(true);
  });

  it("shows the button once leaving full screen has settled", async () => {
    vi.useFakeTimers();
    try {
      // macOS still says "full screen" while its exit animation resizes the window.
      let fullscreen = true;
      setup(diSarli, { display_is_fullscreen: () => fullscreen });
      await act(async () => {});
      await act(async () => fireEvent(window, new Event("resize")));
      fullscreen = false;
      expect(screen.queryByRole("button", { name: "Full screen" })).not.toBeInTheDocument();

      await act(async () => vi.advanceTimersByTime(SETTLE_MS));
      expect(screen.getByRole("button", { name: "Full screen" })).toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });
});

/** Waits until Rust's answer has set a custom property on `element`. */
async function waitForStyle(element: HTMLElement, property: string, value: string) {
  await screen.findByRole("region", { name: "Now playing" });
  await act(async () => {});
  expect(element.style.getPropertyValue(property)).toBe(value);
}
