import { useState } from "react";
import { Folder } from "lucide-react";
import { initials } from "../lib/initials";
import { cn } from "../lib/utils";

const BOX = "h-4 w-4 flex-shrink-0";

/**
 * Riquadro di 16px accanto a un nome (workspace o gruppo): l'immagine, senza immagine le iniziali del nome, e la
 * cartella per un nome senza lettere né cifre. Decorativo: il nome è accanto. Sempre e solo un `<img>` con un URL
 * `data:`: un SVG non entra mai nel DOM come markup.
 */
export default function NameIcon({ src, name }: { src: string | undefined; name: string }) {
  // Un'immagine che il browser non sa decodificare vale come nessuna immagine.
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
  const letters = initials(name);
  if (letters === "") {
    return (
      <span aria-hidden="true" className={cn(BOX, "grid place-items-center text-faint")}>
        <Folder className="h-3.5 w-3.5" />
      </span>
    );
  }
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
