/** What a failed call says: Tauri rejects `invoke` with Rust's error message (a string). */
export function message(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}
