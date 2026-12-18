import { memo } from "react";
import { LIST_END_ROW_ID } from "../../lib/workspaceOrder";
import DropLine from "./DropLine";
import { LIST_END_DROP } from "./useWorkspaceReorder";
import { useRowView } from "./useWorkspaceRow";

/** Spazio sotto l'ultima riga: rilasciando qui si va in fondo all'elenco, fuori dai gruppi. */
function ListEnd() {
  const { drop } = useRowView(LIST_END_ROW_ID);
  return (
    <div aria-hidden {...LIST_END_DROP} className="relative min-h-6 flex-1">
      <DropLine drop={drop} />
    </div>
  );
}

export default memo(ListEnd);
