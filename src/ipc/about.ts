import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** The DJ chose About DJ Milongón in the app's menu. */
export function onOpenAbout(handler: () => void): Promise<UnlistenFn> {
  return listen("open-about", () => handler());
}
