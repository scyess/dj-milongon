import { useEffect, useId, useState, type FormEvent } from "react";
import { create } from "zustand";
import type { ItemId } from "../ipc/bindings/ItemId";
import type { LibraryLink } from "../ipc/bindings/LibraryLink";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { TandaView } from "../ipc/bindings/TandaView";
import { askWriteBackTanda } from "../ipc/tandas";
import { ModalDialog } from "../shared/ModalDialog";
import { useModal } from "../shared/modal";
import { useMilongaStore } from "./milongaStore";
import { textOverride } from "./overrides";

/*
 * Saving a milonga's tanda to the library's Tandas tab (milestone 18,
 * item 3; no 💾→📚 since 2026-12-28, the owner's): from the tanda's
 * right-click menu, "Add New to Library…" and "Update in Library", or a
 * drop into the library (`libraryDrop.ts`).
 */

/** What a tanda never named is suggested to be saved as: "Osvaldo Pugliese 1944". */
function suggestedName(tanda: TandaView): string {
  if (tanda.name) return tanda.name;
  const known = [tanda.info.orchestra, tanda.info.years].filter(Boolean).join(" ");
  return known || tanda.label;
}

/** The tanda whose "Add New to Library" dialog was asked for (`SaveToLibraryDialog` opens it). */
const useAddRequest = create<{ tanda: ItemId | null }>(() => ({ tanda: null }));

/**
 * Opens the dialog to add tanda `id` to the library, a new saved tanda
 * once its name, orchestra and genre are confirmed or changed (even for a
 * tanda linked to one already: it's then linked to the new one).
 */
export function requestAddNew(id: ItemId) {
  useAddRequest.setState({ tanda: id });
}

/**
 * "Update in Library": writes a linked tanda's changes over its saved one,
 * asking first ("Replace [name] in the library with this tanda?").
 */
export async function askToUpdate(tanda: TandaView) {
  const link = tanda.libraryLink ?? null;
  if (link === null) return;
  if (!(await askWriteBackTanda(link.name))) return;
  await updateInLibrary(tanda, link);
}

/**
 * Writes `tanda`'s changes over the saved tanda it's linked to (`link`),
 * asked already.
 */
export async function updateInLibrary(tanda: TandaView, link: LibraryLink) {
  await useMilongaStore.getState().saveToLibrary({
    tanda: tanda.id,
    // Without a name of its own (cleared since), the saved one's stays.
    name: tanda.name ?? link.name,
    orchestra: tanda.overrides.orchestra ?? null,
    genre: tanda.overrides.genre ?? null,
  });
}

/**
 * 📚 on a tanda's header while it's saved in the library (linked to a
 * saved tanda), with ● once it's changed since (the owner's, 2026-12-28):
 * its menu's "Update in Library" saves the changes there.
 */
export function LibraryMark({ link }: { link: LibraryLink }) {
  const saved = `Saved in the library as “${link.name}”`;
  return (
    <span
      className="tanda-library"
      role="img"
      aria-label={link.changed ? `${saved}, changed since` : saved}
      title={
        link.changed
          ? `${saved}, changed since. To save the changes there, right-click this header and choose Update in Library.`
          : saved
      }
    >
      📚
      {link.changed && (
        <span className="tanda-library-dot" aria-hidden="true">
          ●
        </span>
      )}
    </span>
  );
}

/**
 * The "Add New to Library" dialog, for the tanda `requestAddNew` asked
 * for: rendered once, by the milonga's list (the tanda found in `view` by
 * its id; gone meanwhile, by an undo say, the dialog closes).
 */
export function SaveToLibraryDialog({ view }: { view: MilongaView }) {
  const { open, show, close, detail } = useModal<ItemId>();
  const requested = useAddRequest((s) => s.tanda);
  useEffect(() => {
    if (requested === null) return;
    useAddRequest.setState({ tanda: null });
    show(requested);
  }, [requested, show]);
  const tanda = open ? view.tandas.find((t) => t.id === detail) : undefined;
  useEffect(() => {
    if (open && !tanda) close();
  }, [open, tanda, close]);
  return tanda ? <SaveDialog key={tanda.id} tanda={tanda} onClose={close} /> : null;
}

/**
 * The dialog before saving: its name (required), orchestra and genre. It
 * stays open until saved, so what's typed isn't lost to "Replace [name]?"
 * answered No, or a failure. Always a new saved tanda: for one not linked
 * yet, Rust makes one either way.
 */
function SaveDialog({ tanda, onClose }: { tanda: TandaView; onClose: () => void }) {
  const id = useId();
  const [name, setName] = useState(() => suggestedName(tanda));
  const [orchestra, setOrchestra] = useState(tanda.info.orchestra ?? "");
  const [genre, setGenre] = useState(tanda.info.genre ?? "");
  const [busy, setBusy] = useState(false);
  const blank = name.trim() === "";

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (blank || busy) return;
    setBusy(true);
    const saved = await useMilongaStore.getState().saveToLibrary({
      tanda: tanda.id,
      name: name.trim(),
      // The tracks' value again is no override: as in the Tanda tab.
      orchestra: textOverride(orchestra, tanda.derived.orchestra),
      genre: textOverride(genre, tanda.derived.genre),
      asNew: true,
    });
    setBusy(false);
    if (saved) onClose();
  };

  const field = (key: string, label: string, value: string, set: (v: string) => void) => (
    <div className="panel-field">
      <div className="panel-field-head">
        <label htmlFor={`${id}-${key}`}>{label}</label>
      </div>
      <div className="panel-input-row">
        <input
          id={`${id}-${key}`}
          value={value}
          autoFocus={key === "name"}
          aria-invalid={key === "name" && blank ? true : undefined}
          onChange={(e) => set(e.target.value)}
        />
      </div>
    </div>
  );

  return (
    <ModalDialog
      labelledBy={`${id}-title`}
      onClose={onClose}
      keepEscape={() => busy}
      className="save-tanda-dialog"
    >
      <form onSubmit={(event) => void submit(event)}>
        <h2 id={`${id}-title`}>Add New to Library</h2>
        {field("name", "Name", name, setName)}
        {field("orchestra", "Orchestra", orchestra, setOrchestra)}
        {field("genre", "Genre", genre, setGenre)}
        <div className="modal-actions">
          <button type="button" onClick={onClose} disabled={busy}>
            Cancel
          </button>
          <button type="submit" disabled={blank || busy}>
            Save
          </button>
        </div>
      </form>
    </ModalDialog>
  );
}
