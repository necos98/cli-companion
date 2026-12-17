import { useEffect, useRef, useState } from "react";
import { Snowflake } from "lucide-react";
import ProgressBar from "./ProgressBar";
import ProjectSection from "./ProjectSection";
import { GOAL_STATE_LABELS, MILESTONE_STATE_LABELS, formatTargetDate, overdueLabel } from "../../lib/project";
import type { Roadmap, RoadmapGoal, RoadmapMilestone } from "../../lib/project";
import { cn } from "../../lib/utils";

/** Quanto resta evidenziato l'obiettivo raggiunto da un chip. */
const HIGHLIGHT_MS = 2500;

/** Richiesta di portare in vista un obiettivo (`nonce` cambia a ogni clic, così vale anche per lo stesso). */
export interface GoalFocus {
  id: string;
  nonce: number;
  kind?: "goal" | "milestone";
}

interface Props {
  roadmap: Roadmap;
  focus: GoalFocus | null;
  /** L'obiettivo richiesto è stato portato in vista (o non c'è): la richiesta si può dimenticare. */
  onFocused: () => void;
}

function GoalRow({ entry, highlighted }: { entry: RoadmapGoal; highlighted: boolean }) {
  const { goal, progress } = entry;
  const closed = goal.state !== "open";
  return (
    <li
      data-goal-id={goal.id}
      className={cn(
        "flex min-w-0 flex-col gap-1 rounded-md border bg-base px-2.5 py-2 transition-shadow",
        highlighted ? "border-primary ring-2 ring-primary" : "border-border",
        goal.state === "dropped" && "opacity-60",
      )}
    >
      <div className="flex min-w-0 items-center gap-2">
        <span
          className={cn(
            "min-w-0 flex-1 break-words text-[13px] font-medium",
            goal.state === "dropped" && "line-through",
          )}
        >
          {goal.title}
        </span>
        {closed && (
          <span className="flex-shrink-0 rounded border border-border-strong px-1.5 py-px text-[11px] text-text-secondary">
            {GOAL_STATE_LABELS[goal.state]}
          </span>
        )}
      </div>
      {goal.description && (
        <p className="line-clamp-2 break-words text-[11px] text-muted-foreground">{goal.description}</p>
      )}
      <ProgressBar progress={progress} label={`Avanzamento di «${goal.title}»`} />
    </li>
  );
}

function MilestoneCard({ entry, highlighted }: { entry: RoadmapMilestone; highlighted: GoalFocus | null }) {
  const { milestone, goals, progress, overdueDays } = entry;
  const frozen = milestone.state === "frozen";
  return (
    <li
      data-milestone-id={milestone.id}
      className={cn(
        "flex min-w-0 flex-col gap-2 rounded-lg border bg-surface-2/40 p-2.5",
        highlighted?.kind === "milestone" && highlighted.id === milestone.id && "border-primary ring-2 ring-primary",
      )}
    >
      <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
        <h3 className="min-w-0 break-words text-sm font-semibold">{milestone.title}</h3>
        <span
          className={cn(
            "flex flex-shrink-0 items-center gap-1 rounded border px-1.5 py-px text-[11px]",
            frozen ? "border-primary/50 text-primary" : "border-border-strong text-text-secondary",
          )}
        >
          {frozen && <Snowflake className="h-3 w-3" aria-hidden="true" />}
          {MILESTONE_STATE_LABELS[milestone.state]}
        </span>
        {milestone.target_date && (
          <span className="flex-shrink-0 text-[11px] text-muted-foreground">
            entro il {formatTargetDate(milestone.target_date)}
          </span>
        )}
        {overdueDays !== null && (
          <span className="flex-shrink-0 rounded border border-destructive/50 px-1.5 py-px text-[11px] font-medium text-destructive">
            {overdueLabel(overdueDays)}
          </span>
        )}
      </div>
      {milestone.description && (
        <p className="line-clamp-2 break-words text-[11px] text-muted-foreground">{milestone.description}</p>
      )}
      <ProgressBar progress={progress} label={`Avanzamento di «${milestone.title}»`} />
      {goals.length === 0 ? (
        <p className="text-[11px] text-muted-foreground">Nessun obiettivo in questa milestone.</p>
      ) : (
        <ul className="flex flex-col gap-1.5">
          {goals.map((g) => (
            <GoalRow
              key={g.goal.id}
              entry={g}
              highlighted={highlighted?.kind !== "milestone" && highlighted?.id === g.goal.id}
            />
          ))}
        </ul>
      )}
    </li>
  );
}

/**
 * Roadmap: le milestone in ordine con stato, data e ritardo, i loro obiettivi con la barra di avanzamento e, in
 * fondo, gli obiettivi senza milestone. Un chip che chiede un obiettivo lo porta in vista e lo evidenzia un attimo.
 */
export default function ProjectRoadmap({ roadmap, focus, onFocused }: Props) {
  const rootRef = useRef<HTMLDivElement>(null);
  const [highlighted, setHighlighted] = useState<GoalFocus | null>(null);

  // Il timer dell'evidenziazione sopravvive alla fine della richiesta: si ferma solo allo smontaggio.
  const timerRef = useRef<ReturnType<typeof setTimeout>>();
  useEffect(() => () => clearTimeout(timerRef.current), []);

  useEffect(() => {
    if (!focus) return;
    const milestone = focus.kind === "milestone";
    const selector = milestone ? "[data-milestone-id]" : "[data-goal-id]";
    const target = [...(rootRef.current?.querySelectorAll<HTMLElement>(selector) ?? [])].find(
      (el) => (milestone ? el.dataset.milestoneId : el.dataset.goalId) === focus.id,
    );
    onFocused();
    if (!target) return;
    const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    target.scrollIntoView({ block: "center", behavior: reduceMotion ? "auto" : "smooth" });
    setHighlighted(focus);
    clearTimeout(timerRef.current);
    timerRef.current = setTimeout(() => setHighlighted(null), HIGHLIGHT_MS);
  }, [focus]); // eslint-disable-line react-hooks/exhaustive-deps

  const empty = roadmap.milestones.length === 0 && roadmap.unassigned.length === 0;
  return (
    <ProjectSection title="Roadmap" count={roadmap.milestones.length}>
      <div ref={rootRef} className="flex min-w-0 flex-col gap-3">
        {empty && (
          <p className="text-xs text-muted-foreground">
            Nessuna milestone né obiettivo: il Project Manager li propone parlando con te.
          </p>
        )}
        {roadmap.milestones.length > 0 && (
          <ol aria-label="Milestone" className="flex flex-col gap-2.5">
            {roadmap.milestones.map((m) => (
              <MilestoneCard key={m.milestone.id} entry={m} highlighted={highlighted} />
            ))}
          </ol>
        )}
        {roadmap.unassigned.length > 0 && (
          <div className="flex flex-col gap-1.5">
            <h3 className="text-[11px] font-medium text-muted-foreground">Obiettivi senza milestone</h3>
            <ul className="flex flex-col gap-1.5">
              {roadmap.unassigned.map((g) => (
                <GoalRow
                  key={g.goal.id}
                  entry={g}
                  highlighted={highlighted?.kind !== "milestone" && highlighted?.id === g.goal.id}
                />
              ))}
            </ul>
          </div>
        )}
      </div>
    </ProjectSection>
  );
}
