import { Check, Copy } from "lucide-react";
import { useCopyToClipboard } from "../../hooks/useCopyToClipboard";

interface CopyHashButtonProps {
  hash: string;
  short: string;
}

/** Hash breve del commit: un clic copia quello intero negli appunti. */
export default function CopyHashButton({ hash, short }: CopyHashButtonProps) {
  const { copied, copy } = useCopyToClipboard("copia dell'hash negli appunti");

  const Icon = copied ? Check : Copy;
  return (
    <button
      type="button"
      onClick={() => copy(hash)}
      title={`Copia l'hash intero (${hash})`}
      aria-label={copied ? "Hash copiato" : `Copia l'hash ${short}`}
      className="inline-flex h-[18px] items-center gap-1 rounded-full border border-border-strong bg-surface px-2 font-mono text-[10.5px] text-text-secondary transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
    >
      {short}
      <Icon className={copied ? "h-3 w-3 text-status-finished" : "h-3 w-3"} aria-hidden="true" />
    </button>
  );
}
