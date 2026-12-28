import { createLiveWidths, type ColumnSet } from "../shared/columnSet";

/**
 * The tandas' columns: their order and widths are the app's preferences,
 * the same in every tanda and every milonga (`trackColumns`,
 * `trackColumnWidths`); every tanda shows a width live while it's dragged.
 */
export const TANDA_COLUMNS: ColumnSet = {
  orderKey: "trackColumns",
  widthsKey: "trackColumnWidths",
  live: createLiveWidths(),
  where: "in every tanda",
  // As milonga.css and columnHeader.css give them; the # column's 32 px.
  table: {
    usual: {
      orchestra: "20%",
      singer: "16%",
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
    fixed: 32,
    floor: 720,
  },
};
