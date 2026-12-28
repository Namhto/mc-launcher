import type { ReactNode } from "react";
import "./table.css";

/** A column. `width` says how much room it has, by a class of the list. Without one it takes what is left. */
export interface Column {
  name: string;
  width?: string;
  /** Its name is only for a screen reader, because what is in it explains itself. */
  isQuiet?: boolean;
}

interface Props {
  /** What is in it, for whoever does not see it. */
  label: string;
  columns: Column[];
  /** Its rows. */
  children: ReactNode;
}

/** A list with columns. The first one names what the row is about, in a `th` with `scope="row"`. */
export const Table = ({ label, columns, children }: Props) => (
  <div className="rows">
    <table className="table" aria-label={label}>
      <thead>
        <tr>
          {columns.map(({ name, width, isQuiet = false }) => (
            <th key={name} scope="col" className={width} aria-label={isQuiet ? name : undefined}>
              {!isQuiet && name}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>{children}</tbody>
    </table>
  </div>
);
