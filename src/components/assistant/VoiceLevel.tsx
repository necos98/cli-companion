import { useStore } from "../../hooks/useStore";
import { cn } from "../../lib/utils";
import { voiceStore } from "../../stores/voice";

/** Soglie delle barre: la prima si accende appena arriva una voce. */
const BARS = [0.15, 0.35, 0.55, 0.75];

/** Quanto riceve il microfono, a barre: se parlando restano spente, la voce non arriva. */
export default function VoiceLevel({ className }: { className?: string }) {
  const level = useStore(voiceStore.level);
  return (
    <span aria-hidden="true" className={cn("flex h-3 items-end gap-[2px]", className)}>
      {BARS.map((threshold, i) => (
        <span
          key={threshold}
          style={{ height: `${((i + 1) / BARS.length) * 100}%` }}
          className={cn("w-[3px] rounded-sm", level >= threshold ? "bg-status-finished" : "bg-border-strong")}
        />
      ))}
    </span>
  );
}
