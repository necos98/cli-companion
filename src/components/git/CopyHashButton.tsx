import { useEffect, useRef, useState } from "react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { Check, Copy } from "lucide-react";
import { report } from "../../lib/errors";

/** Quanto resta il "Copiato" prima di tornare all'etichetta normale. */
const COPIED_MS = 1500;

interface CopyHashButtonProps {
  hash: string;
  short: string;
}

/** Hash breve del commit: un clic copia quello intero negli appunti. */
export default function CopyHashButton({ hash, short }: CopyHashButtonProps) {
  const [copied, setCopied] = useState(false);
  const timer = useRef<number | undefined>(undefined);

  useEffect(() => () => window.clearTimeout(timer.current), []);

  const copy = () => {
    writeText(hash).then(
      () => {
        setCopied(true);
        window.clearTimeout(timer.current);
        timer.current = window.setTimeout(() => setCopied(false), COPIED_MS);
      },
      (e: unknown) => report("copia dell'hash negli appunti", e, { notify: true }),
    );
  };

  const Icon = copied ? Check : Copy;
  return (
    <button
      type="button"
      onClick={copy}
      title={`Copia l'hash intero (${hash})`}
      aria-label={copied ? "Hash copiato" : `Copia l'hash ${short}`}
      className="inline-flex h-[18px] items-center gap-1 rounded-full border border-border-strong bg-surface px-2 font-mono text-[10.5px] text-text-secondary transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
    >
      {short}
      <Icon className={copied ? "h-3 w-3 text-status-finished" : "h-3 w-3"} aria-hidden="true" />
    </button>
  );
}
