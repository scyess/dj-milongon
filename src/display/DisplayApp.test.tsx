import { emit } from "@tauri-apps/api/event";
import { act, render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { DisplayView } from "../ipc/bindings/DisplayView";
import type { TandaInfo } from "../ipc/bindings/TandaInfo";
import { fakeBackend } from "../test/milonga";
import { DisplayApp } from "./DisplayApp";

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
  next: info("Juan D'Arienzo", { genre: "Milonga", years: "1937" }),
};

function setup(initial: DisplayView) {
  fakeBackend({ display_view: () => initial });
  render(<DisplayApp />);
}

/** Rust says the display changed. */
const rustSends = (view: DisplayView) => act(() => emit("display", view));

describe("the display window", () => {
  it("shows the playing tanda, its tracks and the tandas around it", async () => {
    setup(diSarli);
    const now = within(await screen.findByRole("region", { name: "Now playing" }));
    expect(now.getByRole("heading", { name: "Carlos Di Sarli" })).toBeInTheDocument();
    expect(now.getByText("Roberto Rufino")).toBeInTheDocument();
    expect(now.getByText("1940 – 1941 · Tango · Traditional")).toBeInTheDocument();

    const tracks = now.getAllByRole("listitem");
    expect(tracks.map((t) => t.className)).toEqual(["played", "current", ""]);
    expect(tracks[1]).toHaveAttribute("aria-current", "true");
    expect(tracks[1]).toHaveTextContent("Champagne tango" + "Juan D'Arienzo");
    expect(tracks[0]).toHaveTextContent(/^Bahía Blanca$/);

    expect(screen.getByRole("region", { name: "Previous tanda" })).toHaveTextContent(
      "Osvaldo Pugliese · Vals · Traditional",
    );
    expect(screen.getByRole("region", { name: "Next tanda" })).toHaveTextContent(
      "Juan D'Arienzo · Milonga · Traditional",
    );
  });

  it("shows the cortina and the tanda that comes next", async () => {
    setup(diSarli);
    await screen.findByRole("region", { name: "Now playing" });
    await rustSends(cortina);

    const now = within(screen.getByRole("region", { name: "Cortina" }));
    expect(now.getByRole("heading", { name: "Fly me to the moon" })).toBeInTheDocument();
    expect(now.getByText("Frank Sinatra")).toBeInTheDocument();
    const next = within(screen.getByRole("region", { name: "Next tanda" }));
    expect(next.getByRole("heading", { name: "Juan D'Arienzo" })).toBeInTheDocument();
    expect(next.getByText("1937 · Milonga · Traditional")).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Previous tanda" })).not.toBeInTheDocument();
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
    expect(screen.queryByRole("region", { name: "Next tanda" })).not.toBeInTheDocument();

    await rustSends({ kind: "cortina", title: "Silence", artist: null, next: null });
    expect(screen.getByRole("heading", { name: "Silence" })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Next tanda" })).not.toBeInTheDocument();
  });

  it("is blank when nothing is playing", async () => {
    setup(diSarli);
    await screen.findByRole("region", { name: "Now playing" });
    await rustSends({ kind: "idle" });
    expect(screen.getByRole("main")).toBeEmptyDOMElement();
  });

  it("keeps what Rust sent if it arrives before the answer to its question", async () => {
    let answer: (view: DisplayView) => void = () => {};
    fakeBackend({ display_view: () => new Promise<DisplayView>((resolve) => (answer = resolve)) });
    render(<DisplayApp />);
    await rustSends(cortina);
    await act(async () => answer({ kind: "idle" }));
    expect(screen.getByRole("region", { name: "Cortina" })).toBeInTheDocument();
  });
});
