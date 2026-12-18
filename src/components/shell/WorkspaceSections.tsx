import type { ReactNode } from "react";
import type { BoardView } from "../../lib/board";
import { groupActivity } from "../../lib/groupActivity";
import type { Workspace } from "../../lib/tauri";
import { NO_ACTIVITY } from "../../lib/workspaceActivity";
import type { ActivitySignals } from "../../lib/workspaceActivity";
import type { WorkspaceGroup } from "../../lib/workspaceGroups";
import ActivityDot from "../ActivityDot";
import GroupFavicon from "../GroupFavicon";
import WorkspaceCard from "./WorkspaceCard";

interface WorkspaceSectionsProps {
  groups: readonly WorkspaceGroup<Workspace>[];
  ungrouped: readonly Workspace[];
  boards: Readonly<Record<string, BoardView>>;
  /** Quante cose aspettano l'utente, per workspace. */
  waiting: Readonly<Record<string, number>>;
  signals: ActivitySignals;
  now: number;
}

interface SectionProps {
  title: string;
  icon?: ReactNode;
  dot?: ReactNode;
  children: ReactNode;
}

function Section({ title, icon, dot, children }: SectionProps) {
  return (
    <section aria-label={title}>
      <h3 className="m-0 mb-2 flex items-center gap-2 text-[13px] font-semibold text-text-secondary">
        {icon}
        <span className="min-w-0 truncate">{title}</span>
        {dot}
      </h3>
      {children}
    </section>
  );
}

/** Le schede della Home: una sezione per gruppo, poi gli altri workspace. Senza gruppi, solo la griglia. */
export default function WorkspaceSections({
  groups,
  ungrouped,
  boards,
  waiting,
  signals,
  now,
}: WorkspaceSectionsProps) {
  const grid = (workspaces: readonly Workspace[]) => (
    <div className="grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-3">
      {workspaces.map((ws) => (
        <WorkspaceCard
          key={ws.id}
          ws={ws}
          board={boards[ws.id]}
          waiting={waiting[ws.id] ?? 0}
          signal={signals[ws.id] ?? NO_ACTIVITY}
          now={now}
        />
      ))}
    </div>
  );

  if (groups.length === 0) return grid(ungrouped);
  return (
    <div className="flex flex-col gap-5">
      {groups.map((group) => {
        const activity = groupActivity(group.members, signals, now);
        return (
          <Section
            key={group.key}
            title={group.name}
            icon={<GroupFavicon group={group} />}
            dot={activity && <ActivityDot state={activity.state} label={activity.label} />}
          >
            {grid(group.shown)}
          </Section>
        );
      })}
      {ungrouped.length > 0 && <Section title="Altri workspace">{grid(ungrouped)}</Section>}
    </div>
  );
}
