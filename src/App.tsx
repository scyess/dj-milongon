import { useEffect, useState } from "react";
import { getAppVersion } from "./ipc/commands";
import { MilongaPane } from "./milonga/MilongaPane";
import "./App.css";

/**
 * Main window shell. The milonga fills the window; tracks are dragged in
 * from Finder (there is no separate library).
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
        <MilongaPane />
      </main>
    </div>
  );
}

export default App;
