import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import type { TandaSize } from "../ipc/bindings/TandaSize";
import { TandaSizes } from "./TandaSizes";

/** The list as its owner keeps it: each change shown, and recorded. */
function setup(start: TandaSize[]) {
  const changes = vi.fn<(sizes: TandaSize[]) => void>();
  function Owner() {
    const [sizes, setSizes] = useState(start);
    return (
      <TandaSizes
        title="Tanda size by genre"
        sizes={sizes}
        onChange={(next) => {
          changes(next);
          setSizes(next);
        }}
      />
    );
  }
  render(<Owner />);
  return { user: userEvent.setup(), changes };
}

const tango = { genre: "Tango", tracks: 4 };

/** The list as Rust keeps it for a milonga: each change shown only once `answer()` is called. */
function setupLate(start: TandaSize[]) {
  const changes = vi.fn<(sizes: TandaSize[]) => void>();
  let answer = () => {};
  function Owner() {
    const [sizes, setSizes] = useState(start);
    return (
      <TandaSizes
        title="Tanda size by genre"
        sizes={sizes}
        onChange={(next) => {
          changes(next);
          answer = () => setSizes(next);
        }}
      />
    );
  }
  render(<Owner />);
  return { user: userEvent.setup(), changes, answer: () => act(() => answer()) };
}

describe("Tanda size by genre", () => {
  it("adds a genre with +, named and numbered, then sends it", async () => {
    const { user, changes } = setup([tango]);
    await user.click(screen.getByRole("button", { name: "Add a genre" }));
    // Its number first: nothing sent until it's named.
    await user.selectOptions(screen.getByRole("combobox", { name: "Tracks in its tandas" }), "1");
    expect(changes).not.toHaveBeenCalled();
    await user.type(screen.getByRole("textbox", { name: "New genre" }), "Chacarera{Enter}");
    expect(changes).toHaveBeenLastCalledWith([tango, { genre: "Chacarera", tracks: 1 }]);
    expect(screen.getByText("Any other genre: 3 or 4 tracks.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Tanda size by genre" })).toBeInTheDocument();
    expect(screen.getByRole("list", { name: "Tanda size by genre" })).toBeInTheDocument();
  });

  it("changes a genre's number and name, and removes one", async () => {
    const { user, changes } = setup([tango, { genre: "Milonga", tracks: 3 }]);
    await user.selectOptions(
      screen.getByRole("combobox", { name: "Tracks in a Tango tanda" }),
      "3",
    );
    expect(changes).toHaveBeenLastCalledWith([
      { genre: "Tango", tracks: 3 },
      { genre: "Milonga", tracks: 3 },
    ]);
    const name = screen.getByRole("textbox", { name: "Genre Milonga" });
    await user.clear(name);
    await user.type(name, "Vals{Enter}");
    expect(changes).toHaveBeenLastCalledWith([
      { genre: "Tango", tracks: 3 },
      { genre: "Vals", tracks: 3 },
    ]);
    await user.click(screen.getByRole("button", { name: "Remove Tango" }));
    expect(changes).toHaveBeenLastCalledWith([{ genre: "Vals", tracks: 3 }]);
  });

  it("refuses a genre listed already, or a blank one, putting the name back", async () => {
    const { user, changes } = setup([tango, { genre: "Vals", tracks: 3 }]);
    const vals = screen.getByRole("textbox", { name: "Genre Vals" });
    await user.clear(vals);
    await user.type(vals, " tango {Enter}");
    expect(screen.getByText("tango is listed already.")).toBeInTheDocument();
    expect(vals).toHaveValue("Vals");
    await user.clear(vals);
    await user.tab();
    expect(vals).toHaveValue("Vals");
    expect(changes).not.toHaveBeenCalled();
  });

  it("drops a genre added and not named with its ×", async () => {
    const { user, changes } = setup([]);
    await user.click(screen.getByRole("button", { name: "Add a genre" }));
    // Leaving it blank keeps the row, to be named.
    await user.tab();
    expect(screen.getByRole("textbox", { name: "New genre" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Remove the new genre" }));
    expect(screen.queryByRole("textbox", { name: "New genre" })).not.toBeInTheDocument();
    expect(changes).not.toHaveBeenCalled();
  });
});

describe("Tanda size by genre, while Rust answers", () => {
  it("keeps a renamed row, and the keyboard on it, until the list comes back", async () => {
    const { user, answer } = setupLate([tango]);
    const name = screen.getByRole("textbox", { name: "Genre Tango" });
    await user.clear(name);
    await user.type(name, "Vals{Enter}");
    expect(name).toHaveValue("Vals");
    await answer();
    expect(screen.getByRole("textbox", { name: "Genre Vals" })).toBe(name);
    expect(name).toHaveFocus();
  });

  it("keeps a genre just added on screen, focused, until the list comes back", async () => {
    const { user, changes, answer } = setupLate([tango]);
    await user.click(screen.getByRole("button", { name: "Add a genre" }));
    const added = screen.getByRole("textbox", { name: "New genre" });
    await user.type(added, "Vals{Enter}");
    expect(changes).toHaveBeenLastCalledWith([tango, { genre: "Vals", tracks: 4 }]);
    expect(added).toHaveValue("Vals");
    expect(added).toHaveFocus();
    await answer();
    expect(screen.getAllByRole("listitem")).toHaveLength(2);
    expect(screen.getByRole("textbox", { name: "Genre Vals" })).toHaveFocus();
  });

  it("makes a second change on the first, not on the list before it", async () => {
    const { user, changes } = setupLate([tango, { genre: "Vals", tracks: 3 }]);
    const name = screen.getByRole("textbox", { name: "Genre Tango" });
    await user.clear(name);
    await user.type(name, "Milonga{Enter}");
    // Rust hasn't answered: the × still makes its change on the rename.
    await user.click(screen.getByRole("button", { name: "Remove Vals" }));
    expect(changes).toHaveBeenLastCalledWith([{ genre: "Milonga", tracks: 4 }]);
  });

  it("says why a name was refused", async () => {
    const { user } = setupLate([tango]);
    const name = screen.getByRole("textbox", { name: "Genre Tango" });
    await user.clear(name);
    await user.tab();
    expect(screen.getByRole("alert")).toHaveTextContent("A genre needs a name.");
    expect(name).toHaveAccessibleDescription("A genre needs a name.");
  });
});
