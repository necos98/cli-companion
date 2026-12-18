import { ChevronsDownUp, ChevronsUpDown } from "lucide-react";
import { toggleAllGroups } from "../../app/actions/view";
import { useStore } from "../../hooks/useStore";
import { cn } from "../../lib/utils";
import { GROUPS_HELD_OPEN_HINT } from "../../lib/workspaceFilters";
import { hasClosedGroup, navStore } from "../../stores/nav";
import { ICON_BTN } from "./styles";

interface GroupsToggleProps {
  /** Le chiavi di tutti i gruppi, anche di quelli nascosti da ricerca e filtri. */
  keys: ReadonlySet<string>;
  /** Con ricerca o filtri i gruppi sono tenuti aperti: il pulsante resta raggiungibile ma non agisce. */
  forceOpen: boolean;
}

/** Apre tutti i gruppi della sidebar o, se sono già tutti aperti, li chiude. Senza gruppi non c'è. */
export default function GroupsToggle({ keys, forceOpen }: GroupsToggleProps) {
  const expands = useStore(navStore, (s) => hasClosedGroup(s, keys));
  if (keys.size === 0) return null;
  const label = expands ? "Espandi tutti i gruppi" : "Comprimi tutti i gruppi";
  const Icon = expands ? ChevronsUpDown : ChevronsDownUp;
  return (
    <button
      type="button"
      onClick={() => !forceOpen && toggleAllGroups(keys)}
      aria-disabled={forceOpen}
      aria-label={label}
      title={forceOpen ? GROUPS_HELD_OPEN_HINT : label}
      className={cn(ICON_BTN, forceOpen && "cursor-default opacity-40")}
    >
      <Icon aria-hidden="true" />
    </button>
  );
}
