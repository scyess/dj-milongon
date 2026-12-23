/**
 * What "Try to find missing files" did, the milonga's or the library's
 * (milestone 11, step 9), for its notice. Counted in files; named by file
 * name.
 */
export type RepairCounts = {
  /** The missing files looked for. */
  missing: number;
  /** Those found. */
  found: number;
  /** Those with no file of their name in the folder. */
  notFound: string[];
  /** Those with several files of their name, none a better match. */
  unclear: string[];
  /** The library's: of those found, the files the open milonga had missing, repaired there too. */
  inMilonga?: number;
};

/** Some file names, the first few, then how many more. */
function someNames(names: string[], shown = 3): string {
  const listed = names
    .slice(0, shown)
    .map((name) => `“${name}”`)
    .join(", ");
  const more = names.length - shown;
  return more > 0 ? `${listed} and ${more} more` : listed;
}

/** The notice. */
export function describeRepair(result: RepairCounts): string {
  const { missing, found, notFound, unclear, inMilonga = 0 } = result;
  if (missing === 0) return "No files are missing.";
  const files = missing === 1 ? "1 missing file" : `${missing} missing files`;
  const notes = [`Repaired ${found} of ${files}.`];
  if (inMilonga > 0) {
    notes.push(
      inMilonga === 1
        ? "1 was repaired in the milonga too."
        : `${inMilonga} were repaired in the milonga too.`,
    );
  }
  if (notFound.length > 0) {
    notes.push(notFound.length === 1 ? "1 wasn't found." : `${notFound.length} weren't found.`);
  }
  if (unclear.length > 0) {
    const were = unclear.length === 1 ? "was" : "were";
    notes.push(
      `${someNames(unclear)} ${were} found in several places, none a better match, so left as ${unclear.length === 1 ? "it was" : "they were"}.`,
    );
  }
  return notes.join(" ");
}
