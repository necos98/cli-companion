import type { ChatSessionUsage } from "../../bindings/ChatSessionUsage";
import { useStore } from "../../hooks/useStore";
import { usageStats } from "../../lib/chatUsage";
import { cn } from "../../lib/utils";
import { usageStore } from "../../stores/usage";
import { DropdownMenu, DropdownMenuContent, DropdownMenuTrigger } from "../ui/dropdown-menu";

const tokens = new Intl.NumberFormat("it-IT");
const format = (n: number | null) => (n === null ? "—" : tokens.format(n));

export default function ChatUsageIndicator({ tabId, usage }: { tabId: string; usage?: ChatSessionUsage | null }) {
  const transcript = useStore(usageStore, (s) => s.sessions[tabId]);
  const { used, limit, remaining, percent, input, output } = usageStats(usage, transcript);
  const label = percent === null ? "Statistiche della chat" : `Contesto utilizzato al ${Math.round(percent)}%`;
  const rows = [
    ["Utilizzato", used],
    ["Disponibile", remaining],
    ["Capacità", limit],
    ["Token in input", input],
    ["Token in output", output],
  ] as const;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button
          type="button"
          title={label}
          aria-label={label}
          className="flex size-8 shrink-0 items-center justify-center rounded-full text-text-secondary hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring"
        >
          <svg
            viewBox="0 0 24 24"
            className="size-5 -rotate-90"
            fill="none"
            stroke="currentColor"
            strokeWidth="3"
            aria-hidden="true"
          >
            <circle
              cx="12"
              cy="12"
              r="9"
              opacity={percent === null ? 0.6 : 0.25}
              strokeDasharray={percent === null ? "2 2" : undefined}
            />
            {percent !== null && (
              <circle
                cx="12"
                cy="12"
                r="9"
                pathLength="100"
                strokeDasharray={`${percent} 100`}
                className={cn(
                  percent >= 95 ? "text-destructive" : percent >= 80 ? "text-status-attention" : "text-sky-500",
                )}
              />
            )}
          </svg>
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent side="top" align="end" className="w-64 p-4 text-sm" aria-label="Statistiche della chat">
        <div className="mb-2 flex justify-between font-medium">
          Contesto {percent !== null && <span>{Math.round(percent)}%</span>}
        </div>
        <dl>
          {rows.map(([name, value], i) => (
            <div key={name} className={cn("flex justify-between py-1", i === 3 && "mt-2 border-t pt-3")}>
              <dt className="text-text-secondary">{name}</dt>
              <dd className="tabular-nums">{format(value)}</dd>
            </div>
          ))}
        </dl>
        {rows.some(([, n]) => n === null) && (
          <p className="mt-2 text-xs text-faint">Il trattino indica un dato non disponibile.</p>
        )}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
