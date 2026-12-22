import { resetColumns, useColumnsUsual, type ColumnSet } from "./columnSet";

/**
 * "Reset columns": `set`'s columns all shown again, in their usual order
 * and widths. Off while they're so already.
 */
export function ResetColumns({
  set,
  title,
  className,
}: {
  set: ColumnSet;
  title: string;
  className: string;
}) {
  const usual = useColumnsUsual(set);
  return (
    <button
      type="button"
      className={className}
      disabled={usual}
      title={title}
      onClick={() => resetColumns(set)}
    >
      Reset columns
    </button>
  );
}
