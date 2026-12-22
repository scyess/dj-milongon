import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { fakeBackend } from "../test/milonga";
import { CommentButton } from "./CommentButton";
import { commentPreview, initialNotesState, useNotesStore } from "./notesStore";
import { RatingStars } from "./RatingStars";

const PATH = "/music/Recuerdo.mp3";

function backend(notes: Record<string, unknown> = {}) {
  return fakeBackend({
    library_notes: () => notes,
    library_set_comment: () => null,
    library_set_rating: () => null,
  });
}

describe("a track's rating", () => {
  beforeEach(() => useNotesStore.setState(initialNotesState));

  it("is set by a star, and cleared by the same star again", async () => {
    const user = userEvent.setup();
    const calls = backend();
    const row = vi.fn();
    render(
      <div onClick={row}>
        <RatingStars path={PATH} name="Recuerdo" />
      </div>,
    );
    await user.click(screen.getByRole("button", { name: "3 stars" }));
    expect(calls.find((c) => c.cmd === "library_set_rating")?.args).toEqual({
      path: PATH,
      rating: 3,
    });
    expect(screen.getByRole("button", { name: "3 stars" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("group", { name: "Rating of Recuerdo" })).toHaveTextContent("★★★☆☆");
    await user.click(screen.getByRole("button", { name: "3 stars" }));
    expect(calls.filter((c) => c.cmd === "library_set_rating")[1].args.rating).toBeNull();
    expect(useNotesStore.getState().notes[PATH]).toBeUndefined();
    // Its clicks are its own: the row isn't selected.
    expect(row).not.toHaveBeenCalled();
  });
});

describe("a track's comments", () => {
  beforeEach(() => useNotesStore.setState(initialNotesState));

  it("are faint with none, and their first 30 characters as 📄's tooltip", async () => {
    backend({ [PATH]: { comment: "A long introduction, then the singer comes in late" } });
    await act(() => useNotesStore.getState().load());
    render(
      <>
        <CommentButton path={PATH} name="Recuerdo" />
        <CommentButton path="/music/Nada.mp3" name="Nada" />
      </>,
    );
    const with_ = screen.getByRole("button", { name: "Comments on Recuerdo" });
    expect(with_).toHaveAttribute("title", "A long introduction, then the…");
    expect(with_).not.toHaveClass("empty");
    expect(screen.getByRole("button", { name: "Add comments on Nada" })).toHaveClass("empty");
    expect(commentPreview("  Short  ")).toBe("Short");
    expect(commentPreview(" ")).toBeNull();
  });

  it("are edited in a box, kept when it closes (Escape, or a press elsewhere)", async () => {
    const user = userEvent.setup();
    const calls = backend();
    const row = vi.fn();
    render(
      <div onKeyDown={row} onClick={row}>
        <CommentButton path={PATH} name="Recuerdo" />
        <button type="button">Elsewhere</button>
      </div>,
    );
    await user.click(screen.getByRole("button", { name: "Add comments on Recuerdo" }));
    const box = screen.getByRole("textbox", { name: "Comments on Recuerdo" });
    expect(box).toHaveFocus();
    await user.type(box, "Great intro");
    // Its keys stay its own: Delete and the arrows edit the text, not the row.
    expect(row).not.toHaveBeenCalled();
    expect(calls.some((c) => c.cmd === "library_set_comment")).toBe(false);
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(calls.find((c) => c.cmd === "library_set_comment")?.args).toEqual({
      path: PATH,
      comment: "Great intro",
    });
    expect(screen.getByRole("button", { name: "Comments on Recuerdo" })).toHaveFocus();

    // Opened again, emptied, closed by a press elsewhere: none.
    await user.click(screen.getByRole("button", { name: "Comments on Recuerdo" }));
    await user.clear(screen.getByRole("textbox"));
    fireEvent.pointerDown(screen.getByRole("button", { name: "Elsewhere" }));
    await waitFor(() =>
      expect(calls.filter((c) => c.cmd === "library_set_comment")[1]?.args.comment).toBeNull(),
    );
    // Unchanged: nothing sent.
    await user.click(screen.getByRole("button", { name: "Add comments on Recuerdo" }));
    await user.keyboard("{Escape}");
    expect(calls.filter((c) => c.cmd === "library_set_comment")).toHaveLength(2);
  });
});

describe("keeping the comments and ratings", () => {
  beforeEach(() => useNotesStore.setState(initialNotesState));

  it("keeps what's typed when the box goes while open (its row scrolled away)", async () => {
    const user = userEvent.setup();
    const calls = backend();
    const { unmount } = render(<CommentButton path={PATH} name="Recuerdo" />);
    await user.click(screen.getByRole("button", { name: "Add comments on Recuerdo" }));
    await user.type(screen.getByRole("textbox"), "Ends abruptly");
    unmount();
    await waitFor(() =>
      expect(calls.find((c) => c.cmd === "library_set_comment")?.args).toEqual({
        path: PATH,
        comment: "Ends abruptly",
      }),
    );
  });

  it("sends changes one after the other, in order", async () => {
    let answer: () => void = () => {};
    const sent: unknown[] = [];
    fakeBackend({
      library_notes: () => ({}),
      library_set_rating: (args) => {
        sent.push(args.rating);
        // The first is slow: the second waits for it.
        return sent.length === 1 ? new Promise<null>((done) => (answer = () => done(null))) : null;
      },
    });
    const store = useNotesStore.getState();
    const first = store.setRating(PATH, 3);
    const second = store.setRating(PATH, null);
    await Promise.resolve();
    expect(sent).toEqual([3]);
    answer();
    await Promise.all([first, second]);
    expect(sent).toEqual([3, null]);
    expect(useNotesStore.getState().notes[PATH]).toBeUndefined();
  });

  it("says why a change couldn't be kept, and shows what Rust has", async () => {
    fakeBackend({
      library_notes: () => ({ [PATH]: { rating: 2 } }),
      library_set_rating: () => Promise.reject("the library is locked"),
    });
    await act(() => useNotesStore.getState().setRating(PATH, 5));
    expect(useNotesStore.getState().error).toBe("the library is locked");
    expect(useNotesStore.getState().notes[PATH]?.rating).toBe(2);
  });
});
