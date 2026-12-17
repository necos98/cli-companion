import { useMemo, useState } from "react";
import { filterWorkspaces } from "../lib/workspaceSearch";

/** Testo cercato e workspace che vi corrispondono (barra di ricerca della sidebar e della Home). */
export function useWorkspaceSearch<T extends { name: string; path: string }>(workspaces: readonly T[]) {
  const [query, setQuery] = useState("");
  const shown = useMemo(() => filterWorkspaces(workspaces, query), [workspaces, query]);
  return { query, setQuery, shown };
}
