/**
 * The last part of a path: a file's or folder's name, without the folders
 * it's in. Rust sends paths as the system writes them, so this splits on
 * both "/" (macOS) and "\" (Windows), and ignores a trailing separator.
 */
export function fileName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}
