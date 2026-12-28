import type { ImportCounts } from "../ipc/bindings/ImportCounts";
import type { Exported } from "../ipc/bindings/Exported";
import { fileName } from "../shared/path";
import type { DropResult } from "../ipc/bindings/DropResult";

/** A note for the DJ about a drop, or null if everything went in as expected. */
export function describeDrop(result: DropResult): string | null {
  if (result.added === 0) {
    return "No audio files found in what you dropped.";
  }
  const notes: string[] = [];
  if (result.unused > 0) {
    notes.push(
      `A cortina slot holds one file, so only the first of ${result.unused + 1} was used.`,
    );
  }
  if (result.skipped > 0) {
    const items =
      result.skipped === 1 ? "1 item that isn't" : `${result.skipped} items that aren't`;
    notes.push(`Skipped ${items} audio.`);
  }
  return notes.length > 0 ? notes.join(" ") : null;
}

/** What exporting a playlist did: "Exported 48 files to “Saturday.m3u8”." */
export function describeExport({ path, files, leftOut }: Exported): string {
  const listed = `Exported ${files} ${files === 1 ? "file" : "files"} to “${fileName(path)}”.`;
  if (leftOut === 0) return listed;
  const them = leftOut === 1 ? "1 file was" : `${leftOut} files were`;
  return `${listed} ${them} left out: a line break in a file's name can't go in a playlist.`;
}

const fileCount = (n: number) => `${n} ${n === 1 ? "file" : "files"}`;

/** What importing a playlist made: "Imported 48 files: 12 tandas and 11 cortinas." */
export function describeImport({
  tracks,
  tandas,
  cortinas,
  missing,
  skipped,
}: ImportCounts): string {
  const groups = [
    `${tandas} ${tandas === 1 ? "tanda" : "tandas"}`,
    `${cortinas} ${cortinas === 1 ? "cortina" : "cortinas"}`,
  ].join(" and ");
  const notes = [`Imported ${fileCount(tracks)}: ${groups}.`];
  if (missing > 0) {
    notes.push(
      `${fileCount(missing)} ${missing === 1 ? "is" : "are"} missing (“Find missing tracks” can look for ${missing === 1 ? "it" : "them"}).`,
    );
  }
  if (skipped > 0) {
    notes.push(`${skipped} web ${skipped === 1 ? "address was" : "addresses were"} left out.`);
  }
  return notes.join(" ");
}
