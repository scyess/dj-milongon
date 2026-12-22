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
};
