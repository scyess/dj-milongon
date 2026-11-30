import { useEffect, useState } from "react";
import { getAppVersion } from "./ipc/commands";
import "./App.css";

/**
 * Main window shell. Panes are placeholders until the library (milestone 2)
 * and milonga editor (milestone 4) are built.
 */
function App() {
  const [version, setVersion] = useState<string | null>(null);

  useEffect(() => {
    getAppVersion()
      .then(setVersion)
      .catch(() => setVersion(null));
  }, []);

  return (
    <div className="app">
      <header className="app-header">
        <h1>DJ Milongón</h1>
        {version && <span className="app-version">v{version}</span>}
      </header>
      <main className="app-panes">
        <section className="pane" aria-label="Library">
          <h2>Library</h2>
          <p className="placeholder">No tracks yet.</p>
        </section>
        <section className="pane" aria-label="Milonga">
          <h2>Milonga</h2>
          <p className="placeholder">No milonga open.</p>
        </section>
      </main>
    </div>
  );
}

export default App;
