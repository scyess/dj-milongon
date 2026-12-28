import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { Repaired } from "../ipc/bindings/Repaired";
import { createFakeDrop, fakeBackend, makeTanda, makeTrackView, makeView } from "../test/milonga";
import { useRepairStore } from "../shared/repair";
import { MilongaPane } from "./MilongaPane";
import { initialMilongaState, useMilongaStore } from "./milongaStore";

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

/** One tanda; "La yumba" missing unless `found`. */
function milonga(found = false): MilongaView {
  const tanda = makeTanda(["Recuerdo"]);
  tanda.tracks.push(makeTrackView({ title: "La yumba" }, !found));
  return makeView({ tandas: [tanda] });
}

const button = () => screen.queryByRole("button", { name: "Find missing tracks in the milonga" });

describe("Try to find missing files", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    useRepairStore.setState({ repairing: null });
  });

  it("asks where to look, starting in the last folder, then says how it went", async () => {
    const user = userEvent.setup();
    const repaired: Repaired = {
      view: milonga(true),
      missing: 1,
      found: 1,
      notFound: [],
      unclear: [],
    };
    const calls = fakeBackend({
      milonga_view: () => milonga(),
      repair_folder: () => "/Volumes/Tango",
      "plugin:dialog|open": () => "/Volumes/Tango/Pugliese",
      milonga_repair: () => repaired,
    });
    render(<MilongaPane />);
    await user.click(
      await screen.findByRole("button", { name: "Find missing tracks in the milonga" }),
    );

    expect(await screen.findByText("Repaired 1 of 1 missing file.")).toBeInTheDocument();
    const dialog = calls.find((c) => c.cmd === "plugin:dialog|open");
    expect(dialog?.args.options).toMatchObject({ directory: true, defaultPath: "/Volumes/Tango" });
    expect(calls.find((c) => c.cmd === "milonga_repair")?.args).toEqual({
      folder: "/Volumes/Tango/Pugliese",
      only: null,
    });
    // Nothing missing now: off (grey).
    expect(button()).toBeDisabled();
    expect(button()).toHaveAttribute("title", "No files are missing");
  });

  it("shows a spinner while it looks, and does nothing if no folder is chosen", async () => {
    const user = userEvent.setup();
    let answer: (result: Repaired) => void = () => {};
    let folder: string | null = null;
    const calls = fakeBackend({
      milonga_view: () => milonga(),
      repair_folder: () => null,
      "plugin:dialog|open": () => folder,
      milonga_repair: () => new Promise((resolve) => (answer = resolve)),
    });
    render(<MilongaPane />);
    await user.click(
      await screen.findByRole("button", { name: "Find missing tracks in the milonga" }),
    );
    expect(calls.some((c) => c.cmd === "milonga_repair")).toBe(false);
    expect(button()).toHaveAttribute("title", "Try to find missing files");
    expect(button()?.querySelector(".working")).toBeNull();

    folder = "/Music";
    await user.click(button()!);
    await waitFor(() => expect(button()).toBeDisabled());
    expect(button()).toHaveAttribute("aria-busy", "true");
    // Still found by its name: the spinner covers the words, unseen.
    expect(button()?.querySelector(".working")).not.toBeNull();
    await act(async () =>
      answer({ view: milonga(), missing: 1, found: 0, notFound: ["La yumba.mp3"], unclear: [] }),
    );
    expect(
      await screen.findByText("Repaired 0 of 1 missing file. 1 wasn't found."),
    ).toBeInTheDocument();
    expect(button()).toBeEnabled();
    expect(button()?.querySelector(".working")).toBeNull();
  });

  it("says why when it can't look, and can be tried again", async () => {
    const user = userEvent.setup();
    fakeBackend({
      milonga_view: () => milonga(),
      repair_folder: () => null,
      "plugin:dialog|open": () => "/Volumes/Gone",
      milonga_repair: () => Promise.reject("that folder isn't there any more"),
    });
    render(<MilongaPane />);
    await user.click(
      await screen.findByRole("button", { name: "Find missing tracks in the milonga" }),
    );

    expect(await screen.findByRole("alert")).toHaveTextContent("that folder isn't there any more");
    expect(button()).toBeEnabled();
  });

  it("repairs only its own row, from just after the MISSING tag", async () => {
    const user = userEvent.setup();
    const first = makeTanda(["Recuerdo"]);
    first.tracks.push(makeTrackView({ title: "La yumba" }, true));
    const cortina = makeTrackView({ title: "Fanfare" }, true);
    const view = makeView({ tandas: [first, makeTanda(["Mandria"])], cortinas: [cortina] });
    const yumba = first.tracks[1].id;
    const calls = fakeBackend({
      milonga_view: () => view,
      repair_folder: () => null,
      "plugin:dialog|open": () => "/Music",
      milonga_repair: () => ({ view, missing: 1, found: 1, notFound: [], unclear: [] }),
    });
    render(<MilongaPane />);
    const row = await screen.findByRole("button", { name: "Repair La yumba" });
    expect(row).toHaveAttribute("title", "Try to find this file");
    expect(screen.queryByRole("button", { name: "Repair Recuerdo" })).not.toBeInTheDocument();
    await user.click(row);

    expect(await screen.findByText("Repaired 1 of 1 missing file.")).toBeInTheDocument();
    expect(calls.find((c) => c.cmd === "milonga_repair")?.args).toEqual({
      folder: "/Music",
      only: yumba,
    });
    // Its own click: the row isn't selected.
    expect(screen.getByText("La yumba").closest("tr")).toHaveAttribute("aria-selected", "false");

    await user.click(screen.getByRole("button", { name: "Repair cortina 1" }));
    await waitFor(() =>
      expect(calls.filter((c) => c.cmd === "milonga_repair")[1]?.args).toEqual({
        folder: "/Music",
        only: cortina.id,
      }),
    );
  });

  it("is in a missing track's and cortina's side panel too", async () => {
    const user = userEvent.setup();
    const first = makeTanda(["Recuerdo"]);
    first.tracks.push(makeTrackView({ title: "La yumba" }, true));
    const cortina = makeTrackView({ title: "Fanfare" }, true);
    const view = makeView({ tandas: [first, makeTanda(["Mandria"])], cortinas: [cortina] });
    const calls = fakeBackend({
      milonga_view: () => view,
      repair_folder: () => null,
      "plugin:dialog|open": () => "/Music",
      milonga_repair: () => ({ view, missing: 1, found: 0, notFound: [], unclear: [] }),
    });
    render(<MilongaPane />);
    const panel = () => within(screen.getByRole("tabpanel"));
    await user.click(await screen.findByText("La yumba"));
    expect(
      panel().getByText("The file is missing, so it can't be played or written to."),
    ).toBeInTheDocument();
    await user.click(panel().getByRole("button", { name: "Repair La yumba" }));
    await waitFor(() =>
      expect(calls.find((c) => c.cmd === "milonga_repair")?.args).toEqual({
        folder: "/Music",
        only: first.tracks[1].id,
      }),
    );

    await user.click(screen.getByText(/Fanfare/));
    await user.click(await panel().findByRole("button", { name: "Repair cortina 1" }));
    await waitFor(() =>
      expect(calls.filter((c) => c.cmd === "milonga_repair")[1]?.args).toEqual({
        folder: "/Music",
        only: cortina.id,
      }),
    );
  });

  it("found, goes, and the keyboard's place goes back to its row", async () => {
    const user = userEvent.setup();
    fakeBackend({
      milonga_view: () => milonga(),
      repair_folder: () => null,
      "plugin:dialog|open": () => "/Music",
      milonga_repair: () => ({
        view: milonga(true),
        missing: 1,
        found: 1,
        notFound: [],
        unclear: [],
      }),
    });
    render(<MilongaPane />);
    const row = await screen.findByRole("button", { name: "Repair La yumba" });
    row.focus();
    await user.keyboard("{Enter}");

    expect(await screen.findByText("Repaired 1 of 1 missing file.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Repair La yumba" })).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByText("La yumba").closest("tr")),
    );
  });

  it("all found, stays off, and the keyboard's place goes to the side panel's tab", async () => {
    const user = userEvent.setup();
    fakeBackend({
      milonga_view: () => milonga(),
      repair_folder: () => null,
      "plugin:dialog|open": () => "/Music",
      milonga_repair: () => ({
        view: milonga(true),
        missing: 1,
        found: 1,
        notFound: [],
        unclear: [],
      }),
    });
    render(<MilongaPane />);
    (await screen.findByRole("button", { name: "Find missing tracks in the milonga" })).focus();
    await user.keyboard("{Enter}");

    expect(await screen.findByText("Repaired 1 of 1 missing file.")).toBeInTheDocument();
    expect(button()).toBeDisabled();
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByRole("tab", { selected: true })),
    );
  });

  it("some still missing, the keyboard's place stays on it", async () => {
    const user = userEvent.setup();
    fakeBackend({
      milonga_view: () => milonga(),
      repair_folder: () => null,
      "plugin:dialog|open": () => "/Music",
      milonga_repair: () => ({
        view: milonga(),
        missing: 1,
        found: 0,
        notFound: ["La yumba.mp3"],
        unclear: [],
      }),
    });
    render(<MilongaPane />);
    (await screen.findByRole("button", { name: "Find missing tracks in the milonga" })).focus();
    await user.keyboard("{Enter}");

    expect(await screen.findByText(/1 wasn't found/)).toBeInTheDocument();
    await waitFor(() => expect(button()).toBeEnabled());
    expect(document.activeElement).toBe(button());
  });

  it("is on when only a cortina is missing", async () => {
    const tanda = makeTanda(["Recuerdo"]);
    const cortina = makeTrackView({ title: "Fanfare" }, true);
    fakeBackend({
      milonga_view: () =>
        makeView({ tandas: [tanda, makeTanda(["Mandria"])], cortinas: [cortina] }),
    });
    render(<MilongaPane />);
    await screen.findByText("Recuerdo");
    expect(button()).toBeEnabled();
    expect(button()).toHaveAttribute("title", "Try to find missing files");
  });

  it("opens one dialog for a double-click, and every Repair waits for it", async () => {
    const user = userEvent.setup();
    let answer: (folder: string | null) => void = () => {};
    const calls = fakeBackend({
      milonga_view: () => milonga(),
      repair_folder: () => null,
      "plugin:dialog|open": () => new Promise((resolve) => (answer = resolve)),
    });
    render(<MilongaPane />);
    await user.dblClick(await screen.findByRole("button", { name: "Repair La yumba" }));
    await waitFor(() => expect(button()).toBeDisabled());
    expect(calls.filter((c) => c.cmd === "plugin:dialog|open")).toHaveLength(1);
    // A double-click on it neither plays nor selects its row.
    expect(calls.some((c) => c.cmd === "playback_play_from")).toBe(false);
    expect(screen.getByText("La yumba").closest("tr")).toHaveAttribute("aria-selected", "false");
    // Off, but still saying what it does: files are missing.
    expect(button()).toHaveAttribute("title", "Try to find missing files");

    await act(async () => answer(null));
    expect(button()).toBeEnabled();
  });

  it("is off when no file is missing, and no row has one", async () => {
    fakeBackend({ milonga_view: () => milonga(true) });
    render(<MilongaPane />);
    await screen.findByText("La yumba");
    expect(button()).toBeDisabled();
    expect(button()).toHaveAttribute("aria-busy", "false");
    expect(screen.queryByRole("button", { name: /^Repair La yumba/ })).not.toBeInTheDocument();
  });
});
