import { ArrowLeftRight, ChevronsLeft, ExternalLink, Pause, Play } from "lucide-react";
import type { PanelWidthMode } from "../../lib/taskPanelView";
import PanelHeaderButton from "./PanelHeaderButton";
import PanelTabs from "./PanelTabs";
import type { PanelTabItem } from "./PanelTabs";

interface TaskPanelHeaderProps {
  tabs: readonly PanelTabItem[];
  activeTab: string;
  idPrefix: string;
  onSelectTab: (id: string) => void;
  width: PanelWidthMode;
  onToggleWidth: () => void;
  /** Stato della coda; null finche' la board non e' arrivata (niente pulsante di pausa). */
  paused: boolean | null;
  pausing: boolean;
  onTogglePause: () => void;
  onOpenManager: () => void;
  onCollapse: () => void;
}

/** Intestazione del pannello: tab a sinistra, poi pausa coda, Tasks Manager, larghezza e comprimi. */
export default function TaskPanelHeader({
  tabs,
  activeTab,
  idPrefix,
  onSelectTab,
  width,
  onToggleWidth,
  paused,
  pausing,
  onTogglePause,
  onOpenManager,
  onCollapse,
}: TaskPanelHeaderProps) {
  const wide = width === "wide";
  return (
    <header className="flex h-10 flex-shrink-0 items-center gap-1 border-b bg-pane-header pl-1 pr-2">
      <PanelTabs
        ariaLabel="Sezioni del pannello"
        idPrefix={idPrefix}
        tabs={tabs}
        activeId={activeTab}
        onSelect={onSelectTab}
      />
      {paused !== null && (
        <PanelHeaderButton
          icon={paused ? Play : Pause}
          label={paused ? "Riprendi la coda" : "Metti in pausa la coda"}
          onClick={onTogglePause}
          disabled={pausing}
          iconClassName={paused ? "fill-status-running text-status-running" : undefined}
        />
      )}
      <PanelHeaderButton
        icon={ExternalLink}
        label="Apri Tasks Manager"
        title="Apri Tasks Manager (Ctrl+Maiusc+B)"
        onClick={onOpenManager}
      />
      <PanelHeaderButton
        icon={ArrowLeftRight}
        label={wide ? "Restringi il pannello" : "Allarga il pannello"}
        title={wide ? "Restringi il pannello (Esc)" : "Allarga il pannello"}
        onClick={onToggleWidth}
        iconClassName={wide ? "text-primary" : undefined}
      />
      <PanelHeaderButton icon={ChevronsLeft} label="Comprimi il pannello Task" onClick={onCollapse} />
    </header>
  );
}
