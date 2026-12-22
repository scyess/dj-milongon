import { createLiveWidths, type ColumnSet } from "../shared/columnSet";

/**
 * The library's own columns (the owner's call, 2026-12-21): the same ones
 * a tanda has, but which show, their order and their widths are the
 * library's, kept with the app's preferences (`libraryColumns`,
 * `libraryColumnWidths`), the same for every milonga.
 */
export const LIBRARY_COLUMNS: ColumnSet = {
  orderKey: "libraryColumns",
  widthsKey: "libraryColumnWidths",
  live: createLiveWidths(),
  where: "in the library",
};
