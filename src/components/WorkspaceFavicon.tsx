import { memo } from "react";
import { useStore } from "../hooks/useStore";
import { faviconSrcOf, faviconsStore } from "../stores/favicons";
import NameIcon from "./NameIcon";

/** Favicon del progetto (o la sua icona, vedi `favicon/candidates.rs`), altrimenti le iniziali del suo nome. */
function WorkspaceFavicon({ workspaceId, name }: { workspaceId: string; name: string }) {
  const src = useStore(faviconsStore, (s) => faviconSrcOf(s, workspaceId));
  return <NameIcon src={src} name={name} />;
}

export default memo(WorkspaceFavicon);
