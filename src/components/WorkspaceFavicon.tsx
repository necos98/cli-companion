import { memo, useState } from "react";
import { Folder } from "lucide-react";
import { useStore } from "../hooks/useStore";
import { initials } from "../lib/initials";
import { cn } from "../lib/utils";
import { faviconSrcOf, faviconsStore } from "../stores/favicons";

/**
 * Cosa mostrare senza favicon, sempre nello stesso riquadro di 16px: niente (`none`), l'icona della
 * cartella attenuata (`folder`, righe allineate nella sidebar) o le iniziali del nome (`initials`, Home).
 */
type Props = { workspaceId: string } & ({ fallback?: "none" | "folder" } | { fallback: "initials"; name: string });

const BOX = "h-4 w-4 flex-shrink-0";

function FolderIcon() {
  return (
    <span aria-hidden="true" className={cn(BOX, "grid place-items-center text-faint")}>
      <Folder className="h-3.5 w-3.5" />
    </span>
  );
}

/**
 * Favicon del progetto (o la sua icona, vedi `favicon/candidates.rs`), 16px, decorativa (il nome è
 * accanto). Sempre e solo un `<img>` con un URL `data:`: un SVG non entra mai nel DOM come markup.
 */
function WorkspaceFavicon(props: Props) {
  const src = useStore(faviconsStore, (s) => faviconSrcOf(s, props.workspaceId));
  // Un'immagine che il browser non sa decodificare vale come nessuna favicon.
  const [brokenSrc, setBrokenSrc] = useState<string | null>(null);

  if (src !== undefined && src !== brokenSrc) {
    return (
      <img
        src={src}
        alt=""
        aria-hidden="true"
        draggable={false}
        onError={() => setBrokenSrc(src)}
        className={cn(BOX, "object-contain")}
      />
    );
  }
  if (props.fallback === "folder") return <FolderIcon />;
  if (props.fallback !== "initials") return null;
  const letters = initials(props.name);
  // Un nome senza lettere né cifre (solo simboli o emoji): la cartella.
  if (letters === "") return <FolderIcon />;
  return (
    <span
      aria-hidden="true"
      className={cn(
        BOX,
        "grid place-items-center rounded-[4px] bg-surface-2 text-[8px] font-semibold leading-none tracking-tight text-text-secondary",
      )}
    >
      {letters}
    </span>
  );
}

export default memo(WorkspaceFavicon);
