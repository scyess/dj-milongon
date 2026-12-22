import { useId, useState, type FormEvent } from "react";
import type { LibraryLink } from "../../ipc/bindings/LibraryLink";
import type { TandaView } from "../../ipc/bindings/TandaView";
import { askWriteBackTanda } from "../../ipc/tandas";
import { ModalDialog } from "../../shared/ModalDialog";
import { useModal } from "../../shared/modal";
import { useMilongaStore } from "../milongaStore";
import { textOverride } from "../overrides";

/** What a tanda never named is suggested to be saved as: "Osvaldo Pugliese 1944". */
function suggestedName(tanda: TandaView): string {
  if (tanda.name) return tanda.name;
  const known = [tanda.info.orchestra, tanda.info.years].filter(Boolean).join(" ");
  return known || tanda.label;
}

/** What the button does now, for its tooltip and its name. */
function action(tanda: TandaView): string {
  const link = tanda.libraryLink ?? null;
  if (tanda.tracks.length === 0) return "Save to Library (an empty tanda can't be saved)";
  if (link === null) return "Save to Library";
  return link.changed ? "Write changes back to library" : "Saved in the library, unchanged";
}

/**
 * "💾→📚" on the Tanda tab and the tanda's card: saves the tanda to the
 * library's Tandas tab, after a dialog to confirm or change its name,
 * orchestra and genre. Once saved, the tanda is linked to it: unchanged,
 * the button is off; changed (●), it writes the changes back, asking first.
 */
export function SaveToLibrary({ tanda }: { tanda: TandaView }) {
  const dialog = useModal();
  const link = tanda.libraryLink ?? null;

  const writeBack = async (saved: LibraryLink) => {
    if (!(await askWriteBackTanda(saved.name))) return;
    await useMilongaStore.getState().saveToLibrary({
      tanda: tanda.id,
      // Without a name of its own (cleared since), the saved one's stays.
      name: tanda.name ?? saved.name,
      orchestra: tanda.overrides.orchestra ?? null,
      genre: tanda.overrides.genre ?? null,
    });
  };

  return (
    <>
      <button
        type="button"
        className={link?.changed ? "save-to-library changed" : "save-to-library"}
        disabled={tanda.tracks.length === 0 || (link !== null && !link.changed)}
        title={action(tanda)}
        aria-label={action(tanda)}
        onClick={() => (link ? void writeBack(link) : dialog.show())}
      >
        💾→📚{link?.changed && <span aria-hidden="true">●</span>}
      </button>
      {dialog.open && <SaveDialog tanda={tanda} onClose={dialog.close} />}
    </>
  );
}

/**
 * The dialog before saving: its name (required), orchestra and genre. It
 * stays open until saved, so what's typed isn't lost to "Replace [name]?"
 * answered No, or a failure.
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
        <h2 id={`${id}-title`}>Save to Library</h2>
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
