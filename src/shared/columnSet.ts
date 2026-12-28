import { useEffect, type RefObject } from "react";
import { create, type StoreApi, type UseBoundStore } from "zustand";
import { usePreferencesStore } from "../settings/preferencesStore";
import { widthVariables, withWidths, type TableWidths, type Widths } from "./columnWidths";
import type { WidthChanges } from "./ColumnResizer";
import { DEFAULT_COLUMNS } from "./trackColumns";

/**
 * A table's columns (the tandas', the library's): which preferences keep
 * their order and widths, and the widths shown while a divider is dragged.
 * Passed to the code both tables share (in Java terms, the Strategy
 * pattern's strategy object).
 */
export type ColumnSet = {
  orderKey: "trackColumns" | "libraryColumns";
  widthsKey: "trackColumnWidths" | "libraryColumnWidths";
  /** The widths of the columns being resized while the DJ drags; null otherwise. */
  live: UseBoundStore<StoreApi<Widths | null>>;
  /** Where a width applies, for the divider's tooltip ("in every tanda"). */
  where: string;
  /** Its columns' usual widths, and the rest of its least width. */
  table: TableWidths;
};

/** A table's store of the widths shown while a divider is dragged. */
export function createLiveWidths() {
  return create<Widths | null>(() => null);
}

/** Keeps `set`'s widths (null: back to the usual width), keeping the others'. */
export function saveWidths(set: ColumnSet, changes: WidthChanges) {
  const { preferences, change } = usePreferencesStore.getState();
  void change({ [set.widthsKey]: withWidths(preferences[set.widthsKey], changes) });
}

/** Whether `set`'s columns are the usual ones, in the usual order, at their usual widths. */
export function useColumnsUsual(set: ColumnSet): boolean {
  const order = usePreferencesStore((s) => s.preferences[set.orderKey].join());
  const resized = usePreferencesStore((s) => Object.keys(s.preferences[set.widthsKey]).length);
  return order === DEFAULT_COLUMNS.join() && resized === 0;
}

/** Puts `set`'s columns back: the usual ones, in the usual order and widths. */
export function resetColumns(set: ColumnSet) {
  void usePreferencesStore
    .getState()
    .change({ [set.orderKey]: [...DEFAULT_COLUMNS], [set.widthsKey]: {} });
}

/**
 * Gives `element` the CSS variables of `set`'s widths (`--w-<column>`: the
 * dragged ones while a divider is dragged, else the saved ones) and its
 * table's least width (`--table-min`), set directly, not through React, so
 * a divider's drag redraws no row.
 */
export function useWidthVariables(element: RefObject<HTMLElement | null>, set: ColumnSet) {
  useEffect(() => {
    let applied: string[] = [];
    const apply = () => {
      const node = element.current;
      if (!node) return;
      const { preferences } = usePreferencesStore.getState();
      const variables = widthVariables(
        preferences[set.widthsKey],
        set.live.getState(),
        preferences[set.orderKey],
        set.table,
      );
      for (const name of applied) node.style.removeProperty(name);
      for (const [name, value] of Object.entries(variables)) node.style.setProperty(name, value);
      applied = Object.keys(variables);
    };
    apply();
    const unsubscribe = [usePreferencesStore.subscribe(apply), set.live.subscribe(apply)];
    return () => unsubscribe.forEach((stop) => stop());
  }, [element, set]);
}
