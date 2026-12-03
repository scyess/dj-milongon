import type { MilongaView } from "../../ipc/bindings/MilongaView";
import type { TandaOverrides } from "../../ipc/bindings/TandaOverrides";
import { usePlayerStore } from "../../player/playerStore";
import { useMilongaStore } from "../milongaStore";
import { textOverride } from "../overrides";
import { OverrideField, StyleField } from "./fields";
import { useOverrideEditor } from "./useOverrideEditor";

type TandaKey = "orchestra" | "singer" | "years" | "genre";

/** A tanda: play it, and edit its header (derived from its tracks unless overridden). */
export function TandaPanel({ view, index }: { view: MilongaView; index: number }) {
  const { edit, removeSelected } = useMilongaStore.getState();
  const { playFrom } = usePlayerStore.getState();
  const tanda = view.tandas[index];
  const { info, derived, overrides } = tanda;
  const setOverrides = useOverrideEditor(overrides, (next: TandaOverrides) =>
    edit({ kind: "setTandaOverrides", index, overrides: next }),
  );

  const field = (name: TandaKey, label: string) => (
    <OverrideField
      key={`tanda:${index}:${name}:${info[name]}`}
      label={label}
      shown={info[name] ?? ""}
      original={derived[name] ?? ""}
      overridden={overrides[name] != null}
      origin="From tracks"
      onCommit={(typed) =>
        setOverrides({ ...overrides, [name]: textOverride(typed, derived[name]) })
      }
      onReset={() => setOverrides({ ...overrides, [name]: null })}
    />
  );

  return (
    <>
      <h3 className="panel-title">Tanda {index + 1}</h3>
      <p className="panel-subtitle">
        {tanda.tracks.length} {tanda.tracks.length === 1 ? "track" : "tracks"}
      </p>
      <div className="panel-actions">
        <button
          type="button"
          onClick={() => playFrom({ kind: "track", tanda: index, index: 0 })}
          disabled={tanda.tracks.length === 0}
          title="Play the milonga from this tanda, replacing what's playing"
        >
          ▶ Play this tanda
        </button>
      </div>
      {field("orchestra", "Orchestra")}
      {field("singer", "Singer")}
      {field("years", "Years")}
      {field("genre", "Genre")}
      <StyleField
        key={`tanda:${index}:style:${info.style}`}
        value={info.style ?? ""}
        standard={derived.style ?? ""}
        onChange={(style) =>
          setOverrides({ ...overrides, style: style === derived.style ? null : style })
        }
      />
      <p className="panel-note">
        The other fields come from the tracks unless you change them. Saved in this milonga only.
      </p>
      <div className="panel-actions">
        <button type="button" className="danger" onClick={removeSelected}>
          Remove tanda
        </button>
      </div>
    </>
  );
}
