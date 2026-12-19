import { ModalDialog } from "../shared/ModalDialog";
import { useModal } from "../shared/modal";
import { DisplayOnField } from "./DisplayOnField";
import {
  clearError,
  closeDisplayWindow,
  openDisplayWindow,
  useDisplayWindow,
} from "./useDisplayWindow";

/**
 * 🖥️, by the milonga's name (the owner's, 2026-12-19): another way to the
 * display window. Closed, it asks where ("Display on", shared with the
 * Display section) and opens it; open, it shows 🚫 over the 🖥️ and closes it
 * at once. Kept in step with the Display section's button, wherever the
 * display is opened or closed (its own window too).
 */
export function DisplayButton() {
  const display = useDisplayWindow();
  // Its focus goes back to the 🖥️ as Settings' and About's does.
  const dialog = useModal();
  // While an open is under way, the dialog waits for it (its result closes it).
  const close = () => {
    if (!display.busy) dialog.close();
  };

  const ask = () => {
    // Fresh: a projector plugged in since is offered, no old error shown.
    clearError();
    void display.refresh();
    dialog.show();
  };

  const open = async () => {
    if (await openDisplayWindow()) dialog.close();
  };

  return (
    <>
      <button
        type="button"
        className="display-button"
        title={display.toggleLabel}
        aria-label={display.toggleLabel}
        disabled={!display.canAct}
        onClick={() => (display.open ? void closeDisplayWindow() : ask())}
      >
        <span aria-hidden="true">🖥️</span>
        {display.open && (
          <span className="display-button-off" aria-hidden="true">
            🚫
          </span>
        )}
      </button>
      {dialog.open && (
        <ModalDialog
          labelledBy="display-dialog-title"
          onClose={close}
          keepEscape={() => display.busy}
          className="display-dialog"
        >
          <h2 id="display-dialog-title">Open display</h2>
          <DisplayOnField id="display-dialog-on" />
          {display.error && (
            <p className="panel-error" role="status">
              {display.error}
            </p>
          )}
          <div className="modal-actions">
            <button type="button" onClick={close} disabled={display.busy}>
              Cancel
            </button>
            <button
              type="button"
              // Opens with the focus here: Enter opens the display at once.
              autoFocus
              disabled={!display.canAct}
              onClick={() => void open()}
            >
              Open display
            </button>
          </div>
        </ModalDialog>
      )}
    </>
  );
}
