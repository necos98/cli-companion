import { useStore } from "../hooks/useStore";
import type { WorkspaceGroup } from "../lib/workspaceGroups";
import { faviconsStore, firstFaviconSrcOf } from "../stores/favicons";
import NameIcon from "./NameIcon";

/**
 * Icona di un gruppo: la favicon del primo membro che ne ha una, altrimenti le iniziali del gruppo. Conta anche i
 * membri nascosti: non cambia con ricerca e filtri.
 */
export default function GroupFavicon({ group }: { group: WorkspaceGroup<{ id: string }> }) {
  const src = useStore(faviconsStore, (s) => firstFaviconSrcOf(s, group.members));
  return <NameIcon src={src} name={group.name} />;
}
