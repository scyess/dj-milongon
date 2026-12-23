import { afterEach, describe, expect, it, vi } from "vitest";
import { historyKey, isTextField, undoOrRedo } from "./textField";

describe("text fields", () => {
  afterEach(() => {
    document.body.innerHTML = "";
  });

  it("knows a field typed into from other controls", () => {
    document.body.innerHTML = `
      <input id="text"><input id="number" type="number"><input id="range" type="range">
      <input id="color" type="color"><input id="locked" readonly><textarea id="area"></textarea>
      <div id="editable" contenteditable="true"></div><button id="button"></button>`;
    const is = (id: string) => isTextField(document.getElementById(id));
    expect(is("text")).toBe(true);
    expect(is("number")).toBe(true);
    expect(is("area")).toBe(true);
    expect(is("range")).toBe(false);
    expect(is("color")).toBe(false);
    expect(is("locked")).toBe(false);
    expect(is("button")).toBe(false);
    expect(isTextField(null)).toBe(false);
  });

  it("undoes the typing in a text field, the milonga's change elsewhere", () => {
    document.body.innerHTML = `<input id="name"><button id="other"></button>`;
    const execCommand = vi.fn(() => true);
    Object.defineProperty(document, "execCommand", { value: execCommand, configurable: true });
    const milonga = vi.fn();
    document.getElementById("name")!.focus();
    undoOrRedo("undo", milonga);
    expect(execCommand).toHaveBeenCalledWith("undo");
    expect(milonga).not.toHaveBeenCalled();
    document.getElementById("other")!.focus();
    undoOrRedo("redo", milonga);
    expect(milonga).toHaveBeenCalledOnce();
    // Nothing typed to undo in the field: the milonga's change.
    execCommand.mockReturnValue(false);
    document.getElementById("name")!.focus();
    undoOrRedo("undo", milonga);
    expect(milonga).toHaveBeenCalledTimes(2);
  });
});

describe("historyKey", () => {
  const key = (key: string, more = {}) => ({
    key,
    metaKey: false,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    ...more,
  });

  it("reads ⌘Z and ⇧⌘Z on a Mac, and Ctrl+Z, Ctrl+Shift+Z and Ctrl+Y elsewhere", () => {
    expect(historyKey(key("z", { metaKey: true }), true)).toBe("undo");
    expect(historyKey(key("Z", { metaKey: true, shiftKey: true }), true)).toBe("redo");
    expect(historyKey(key("z", { ctrlKey: true }), false)).toBe("undo");
    expect(historyKey(key("y", { ctrlKey: true }), false)).toBe("redo");
  });

  it("leaves other keys alone, and Ctrl+Y on a Mac (a text field's paste)", () => {
    expect(historyKey(key("y", { ctrlKey: true }), true)).toBeNull();
    expect(historyKey(key("z"), true)).toBeNull();
    expect(historyKey(key("z", { metaKey: true, altKey: true }), true)).toBeNull();
    expect(historyKey(key("s", { metaKey: true }), true)).toBeNull();
  });
});
