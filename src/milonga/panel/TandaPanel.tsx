import type { MilongaView } from "../../ipc/bindings/MilongaView";
import type { TandaOverrides } from "../../ipc/bindings/TandaOverrides";
import { usePlayerStore } from "../../player/playerStore";
import { useMilongaStore } from "../milongaStore";
import { textOverride } from "../overrides";
import { TandaName } from "../TandaName";
import { StyleField, TextField } from "./fields";
import { OwnDisplay } from "./OwnDisplay";
import { PanelTitle } from "./PanelTitle";
import { SaveToLibrary } from "./SaveToLibrary";
import { useOverrideEditor } from "./useOverrideEditor";

type TandaKey = "orchestra" | "singer" | "years" | "genre";

/**
 * A tanda: play it, and edit its header. The header comes from its tracks
 * until the DJ changes a field; that's saved in the milonga only (never in
 * the tracks' files), so unlike a track's fields there's nothing to mark,
 * and no going back: the DJ just types what the header should say.
 */
export function TandaPanel({ view, index }: { view: MilongaView; index: number }) {
  const { edit, removeTanda } = useMilongaStore.getState();
  const { playFrom } = usePlayerStore.getState();
  const tanda = view.tandas[index];
  const { info, derived, overrides } = tanda;
  const setOverrides = useOverrideEditor(overrides, (next: TandaOverrides) =>
    edit({ kind: "setTandaOverrides", index, overrides: next }),
  );

  const field = (name: TandaKey, label: string) => (
    <TextField
      key={`tanda:${index}:${name}:${info[name]}`}
      label={label}
      shown={info[name] ?? ""}
      // The tracks' value again is no override: the header follows them.
      onCommit={(typed) =>
        setOverrides({ ...overrides, [name]: textOverride(typed, derived[name]) })
      }
    />
  );

  return (
    <>
      <PanelTitle
        remove={{
          label: "Remove tanda",
          title: "Remove this tanda",
          // This tab's tanda, by id (as its card's ×), whatever is selected:
          // a track's tanda shows this tab too. Asks first if it has tracks.
          onClick: () => void removeTanda(tanda.id),
        }}
      >
        <TandaName tanda={tanda} />
      </PanelTitle>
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
        <SaveToLibrary tanda={tanda} />
      </div>
      {field("orchestra", "Orchestra")}
      {field("singer", "Singer")}
      {field("years", "Years")}
      {field("genre", "Genre")}
      <StyleField
        key={`tanda:${index}:style:${info.style}`}
        value={info.style ?? ""}
        onChange={(style) =>
          setOverrides({ ...overrides, style: style === derived.style ? null : style })
        }
      />
      <p className="panel-note">
        The other fields come from the tracks unless you change them. Saved in this milonga only.
      </p>
      <OwnDisplay owner={{ kind: "tanda", index }} own={tanda.display} item={tanda.id} />
    </>
  );
}
