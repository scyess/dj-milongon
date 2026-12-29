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
  // As library.css and columnHeader.css give them.
  table: {
    usual: {
      orchestra: "26%",
      singer: "20%",
      year: 52,
      genre: 64,
      time: 52,
      preview: 44,
      album: "18%",
      bitRate: 64,
      bpm: 52,
      rating: 92,
      comments: 44,
      path: 250,
    },
    // ➡'s, at each row's right (library.css's `.col-send`).
    fixed: 30,
    floor: 520,
  },
};
