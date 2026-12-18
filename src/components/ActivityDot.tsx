import type { ActivityState } from "../lib/workspaceActivity";
import { cn } from "../lib/utils";

/**
 * Pallino di attività di un workspace (stili in index.css, `.activity-dot`). Cambia la forma oltre al colore:
 * cerchiato e pulsante = appena finito, pieno = al lavoro, forato = finito da poco.
 */
export default function ActivityDot({
  state,
  label,
  className,
}: {
  state: ActivityState;
  label: string;
  className?: string;
}) {
  return (
    <span
      role="img"
      aria-label={label}
      title={label}
      data-state={state}
      className={cn("activity-dot inline-block", className)}
    />
  );
}
