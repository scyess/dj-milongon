import { useEffect, useState } from "react";
import fontLicensesText from "../../licenses/fonts.txt?raw";
import thirdPartyLicensesText from "../../licenses/third-party.txt?raw";
import licenseText from "../../LICENSE?raw";
import { onOpenAbout } from "../ipc/about";
import { getAppVersion } from "../ipc/commands";
import { useModalOpener } from "../shared/modal";
import { ModalDialog } from "../shared/ModalDialog";

/** Where the source code is (the GPL's offer of it goes with the app). */
export const SOURCE_URL = "https://github.com/scyess/dj-milongon";

/**
 * The About window, opened from the app's menu (About DJ Milongón): the
 * version, the copyright, the GPL's notice, and the license in full, in a
 * box that scrolls (about 20 lines at a time: the owner's call); then the
 * bundled fonts' notices and license (`licenses/fonts.txt`), which the OFL
 * asks to go with them, and the libraries' (`licenses/third-party.txt`). The page
 * shows it rather than the system's About box, which can't show a license
 * that long.
 */
export function AboutDialog() {
  const { open, close } = useModalOpener(onOpenAbout);
  const [version, setVersion] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    getAppVersion()
      .then((v) => {
        if (!cancelled) setVersion(v);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [open]);

  if (!open) return null;
  return (
    <ModalDialog labelledBy="about-title" onClose={close} className="about">
      <h2 id="about-title">DJ Milongón</h2>
      {version && <p className="about-version">Version {version}</p>}
      <p>Organize and play tango tandas for milongas.</p>
      <p>Copyright © 2026 Andrew Thalheimer</p>
      <p className="about-notice">
        DJ Milongón is free software: you can redistribute it and/or modify it under the terms of
        the GNU General Public License as published by the Free Software Foundation, either version
        3 of the License, or (at your option) any later version. It is distributed in the hope that
        it will be useful, but WITHOUT ANY WARRANTY; without even the implied warranty of
        MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the license below for details.
      </p>
      <p>
        Source code: <span className="about-url">{SOURCE_URL}</span>
      </p>
      <h3 id="about-license-title">GNU General Public License, version 3</h3>
      {/* Focusable, so the arrow keys and Page Down scroll it. */}
      <pre
        className="about-license"
        role="region"
        tabIndex={0}
        aria-labelledby="about-license-title"
      >
        {licenseText}
      </pre>
      <h3 id="about-fonts-title">Fonts: SIL Open Font License, version 1.1</h3>
      <p>The display’s fonts come with the app, under their own license.</p>
      <pre
        className="about-license about-fonts"
        role="region"
        tabIndex={0}
        aria-labelledby="about-fonts-title"
      >
        {fontLicensesText}
      </pre>
      <h3 id="about-libraries-title">Open-source libraries</h3>
      <p>DJ Milongón is built with these libraries, under their own licenses.</p>
      <pre
        className="about-license about-libraries"
        role="region"
        tabIndex={0}
        aria-labelledby="about-libraries-title"
      >
        {thirdPartyLicensesText}
      </pre>
      <div className="modal-actions">
        {/* The dialog opens with the focus here, so Escape and Enter work at once. */}
        <button type="button" autoFocus onClick={close}>
          Done
        </button>
      </div>
    </ModalDialog>
  );
}
