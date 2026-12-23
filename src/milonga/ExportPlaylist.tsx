import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { create } from "zustand";
import type { PlaylistFormat } from "../ipc/playlist";
import { ModalDialog } from "../shared/ModalDialog";
import { useModal } from "../shared/modal";
import { useMilongaStore } from "./milongaStore";

/**
 * The Export dialog's asks (by File → Export Playlist…, counted so each
 * opens it) and the last choices, offered again next time (for this run).
 */
export const initialExportState = {
  asked: 0,
  format: "m3u8" as PlaylistFormat,
  relative: false,
};
export const useExportStore = create(() => initialExportState);

/** File → Export Playlist…: opens the Export dialog. */
export function askExport() {
  useExportStore.setState((s) => ({ asked: s.asked + 1 }));
}

/**
 * File → Export Playlist… (milestone 12): first how (M3U8 or M3U, both
 * UTF-8; full paths or paths from the playlist's folder: the owner asked
 * to choose each time), then where (the Save dialog).
 */
export function ExportPlaylist() {
  const asked = useExportStore((s) => s.asked);
  const dialog = useModal();
  const { show } = dialog;
  // Only an ask made while it's here (not one from before it was).
  const seen = useRef(asked);
  useEffect(() => {
    if (asked === seen.current) return;
    seen.current = asked;
    show();
  }, [asked, show]);
  return dialog.open ? <ExportDialog onClose={dialog.close} /> : null;
}

function ExportDialog({ onClose }: { onClose: () => void }) {
  const id = useId();
  const [format, setFormat] = useState(() => useExportStore.getState().format);
  const [relative, setRelative] = useState(() => useExportStore.getState().relative);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    useExportStore.setState({ format, relative });
    // Closed first: the Save dialog comes next.
    onClose();
    void useMilongaStore.getState().exportPlaylist(format, relative);
  };

  const choice = (
    name: string,
    checked: boolean,
    pick: () => void,
    label: string,
    hint: string,
  ) => (
    <label className="export-choice">
      <input type="radio" name={`${id}-${name}`} checked={checked} onChange={pick} />
      <span>
        {label}
        <span className="export-hint">{hint}</span>
      </span>
    </label>
  );

  return (
    <ModalDialog labelledBy={`${id}-title`} onClose={onClose} className="export-dialog">
      <form onSubmit={submit}>
        <h2 id={`${id}-title`}>Export Playlist</h2>
        <p className="export-note">
          The milonga&rsquo;s tracks and cortinas in play order, for other players. Tandas, the
          display and the milonga&rsquo;s settings stay behind.
        </p>
        <fieldset>
          <legend>Format</legend>
          {choice(
            "format",
            format === "m3u8",
            () => setFormat("m3u8"),
            "M3U8 (.m3u8)",
            "Read by most players.",
          )}
          {choice(
            "format",
            format === "m3u",
            () => setFormat("m3u"),
            "M3U (.m3u)",
            "For players that want the older extension.",
          )}
        </fieldset>
        <fieldset>
          <legend>File paths</legend>
          {choice(
            "paths",
            !relative,
            () => setRelative(false),
            "Full paths",
            "The playlist works wherever it's saved, on this computer.",
          )}
          {choice(
            "paths",
            relative,
            () => setRelative(true),
            "Relative to the playlist",
            "The playlist and the music can move together (a USB stick, say). A file on another drive keeps its full path.",
          )}
        </fieldset>
        <div className="modal-actions">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" autoFocus>
            Export…
          </button>
        </div>
      </form>
    </ModalDialog>
  );
}
