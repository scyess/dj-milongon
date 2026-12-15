import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { initialPreferencesState, usePreferencesStore } from "./preferencesStore";
import { useAppearance } from "./useAppearance";

const theme = () => document.documentElement.dataset.theme;
const choose = (appearance: "system" | "light" | "dark") =>
  act(() =>
    usePreferencesStore.setState((s) => ({ preferences: { ...s.preferences, appearance } })),
  );

describe("the app's appearance", () => {
  afterEach(() => {
    usePreferencesStore.setState(initialPreferencesState);
    delete document.documentElement.dataset.theme;
  });

  it("follows the system by default, and the DJ's choice once made", () => {
    renderHook(() => useAppearance());
    expect(theme()).toBeUndefined();
    choose("dark");
    expect(theme()).toBe("dark");
    choose("light");
    expect(theme()).toBe("light");
    choose("system");
    expect(theme()).toBeUndefined();
  });
});
