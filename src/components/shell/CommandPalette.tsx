import { useMemo, useState } from "react";
import type { KeyboardEvent } from "react";
import * as DialogPrimitive from "@radix-ui/react-dialog";
import { Search } from "lucide-react";
import { openAssistant } from "../../app/actions/assistant";
import { startVoiceInPanel, stopVoice } from "../../app/actions/voice";
import { voiceStore } from "../../stores/voice";
import { openHeadroomDashboard } from "../../app/actions/headroom";
import {
  openAddWorkspace,
  openSettings,
  openTransferSettings,
  openWorkspaceSettings,
  openWorkspaceListSettings,
} from "../../app/actions/settings";
import { spawnTab } from "../../app/actions/tabs";
import {
  closePalette,
  focusTerminal,
  goHome,
  goInbox,
  goTerminals,
  openManager,
  openWorkspace,
} from "../../app/actions/view";
import { openWorkspaceFolder } from "../../app/actions/workspaces";
import { storeBoard } from "../../app/boards";
import { useStore } from "../../hooks/useStore";
import { useHeadroomEnabled } from "../../hooks/useView";
import { report } from "../../lib/errors";
import { archivedEntries, filterPalette, movePaletteIndex } from "../../lib/palette";
import type { PaletteEntry } from "../../lib/palette";
import { OPEN_IN_FILE_MANAGER } from "../../lib/platform";
import { api } from "../../lib/tauri";
import type { Workspace } from "../../lib/tauri";
import { cn } from "../../lib/utils";
import { boardsStore } from "../../stores/boards";
import { configStore } from "../../stores/config";
import { layoutStore, viewWorkspaceId } from "../../stores/layout";
import { allSessions } from "../../stores/selectors";
import { runtimeStore } from "../../stores/tabRuntime";
import { tabsStore } from "../../stores/tabs";
import { uiStore } from "../../stores/ui";
import { visibleWorkspaces, workspacesStore } from "../../stores/workspaces";

interface PaletteItem extends PaletteEntry {
  run: () => void;
}

/** Mette in pausa o riprende la coda del workspace. */
function togglePause(ws: Workspace, paused: boolean): void {
  api
    .boardSet(ws.id, { paused: !paused })
    .then(storeBoard)
    .catch((e) => report(paused ? "ripresa della coda" : "pausa della coda", e, { notify: true }));
}

/**
 * Voci della palette, lette dagli archivi all'apertura: azioni sul workspace mostrato e sull'app, posti
 * dove andare, sessioni aperte e task (questi ultimi solo cercando).
 */
function buildItems(headroom: boolean): PaletteItem[] {
  const workspaces = visibleWorkspaces(workspacesStore.getState());
  const boards = boardsStore.getState().boards;
  const shownId = viewWorkspaceId(layoutStore.getState());
  const ws = workspaces.find((w) => w.id === shownId);
  const items: PaletteItem[] = [];

  if (ws) {
    const paused = boards[ws.id]?.paused === true;
    items.push(
      { id: "new-session", group: "Azioni", label: `Nuova sessione in ${ws.name}`, run: () => spawnTab(ws) },
      {
        id: "new-task",
        group: "Azioni",
        label: `Nuovo task in ${ws.name}`,
        run: () => openManager(ws.id, { newTask: true }),
      },
      {
        id: "pause",
        group: "Azioni",
        label: paused ? `Riprendi la coda di ${ws.name}` : `Metti in pausa la coda di ${ws.name}`,
        keywords: "coda pausa riprendi worker",
        run: () => togglePause(ws, paused),
      },
      {
        id: "ws-settings",
        group: "Azioni",
        label: "Impostazioni del workspace",
        hint: ws.name,
        run: () => openWorkspaceSettings(ws),
      },
    );
  }
  items.push(
    {
      id: "assistant",
      group: "Azioni",
      label: "Apri l'assistente",
      hint: "Ctrl+Maiusc+A",
      keywords: "chiedi domanda aiuto jarvis",
      run: openAssistant,
    },
    {
      id: "voice",
      group: "Azioni",
      hint: "Ctrl+Maiusc+Spazio",
      keywords: "voce microfono conversazione assistente jarvis",
      ...(voiceStore.getState().phase === "off"
        ? { label: "Parla con l'assistente", run: startVoiceInPanel }
        : { label: "Spegni il microfono", run: stopVoice }),
    },
    { id: "app-settings", group: "Azioni", label: "Impostazioni dell'app", run: openSettings },
    {
      id: "transfer",
      group: "Azioni",
      label: "Esporta o importa la configurazione",
      keywords: "backup trasferimento nuovo pc replica",
      run: openTransferSettings,
    },
    { id: "add-ws", group: "Azioni", label: "Aggiungi workspace", run: openAddWorkspace },
    ...archivedEntries(workspacesStore.getState().list).map((entry) => ({ ...entry, run: openWorkspaceListSettings })),
  );
  if (ws) {
    items.push({
      id: "open-folder",
      group: "Azioni",
      label: `${OPEN_IN_FILE_MANAGER}: ${ws.name}`,
      keywords: "apri cartella",
      run: () => openWorkspaceFolder(ws.id),
    });
  }
  if (headroom) {
    items.push({
      id: "headroom",
      group: "Azioni",
      label: "Apri la dashboard di Headroom",
      run: openHeadroomDashboard,
    });
  }

  items.push(
    { id: "go-inbox", group: "Vai a", label: "In attesa di te", run: () => goInbox(null) },
    { id: "go-home", group: "Vai a", label: "Home", run: goHome },
    {
      id: "go-terminals",
      group: "Vai a",
      label: "Terminali",
      keywords: "dashboard griglia sessioni tutti",
      run: goTerminals,
    },
    ...workspaces.map((w) => ({
      id: `go-ws:${w.id}`,
      group: "Vai a" as const,
      label: w.name,
      hint: "workspace",
      run: () => openWorkspace(w.id),
    })),
  );

  const names = new Map(workspaces.map((w) => [w.id, w.name]));
  const sessions = allSessions(
    layoutStore.getState().layout,
    tabsStore.getState(),
    runtimeStore.getState(),
    workspaces,
    configStore.getState().builtinLaunches,
  );
  for (const s of sessions) {
    items.push({
      id: `session:${s.key}`,
      group: "Sessioni",
      label: s.label,
      hint: names.get(s.workspaceId),
      keywords: s.worker ? "worker" : undefined,
      run: () => focusTerminal(s.key),
    });
  }

  for (const w of workspaces) {
    for (const t of boards[w.id]?.tasks ?? []) {
      items.push({
        id: `task:${w.id}:${t.id}`,
        group: "Task",
        label: `#${t.id} ${t.title}`,
        hint: w.name,
        run: () => openManager(w.id, { taskId: t.id }),
      });
    }
  }
  return items;
}

/** Il contenuto della palette: montato a ogni apertura, così le voci e la ricerca ripartono da zero. */
function PaletteBody() {
  const headroom = useHeadroomEnabled();
  const all = useMemo(() => buildItems(headroom), [headroom]);
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const shown = useMemo(() => filterPalette(all, query), [all, query]);
  const selected = Math.min(index, Math.max(0, shown.length - 1));

  const run = (item: PaletteItem | undefined) => {
    if (!item) return;
    closePalette();
    // A palette chiusa: un dialogo aperto dall'azione non si sovrappone al suo layer.
    setTimeout(item.run, 0);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      setIndex(movePaletteIndex(selected, e.key === "ArrowDown" ? 1 : -1, shown.length));
    } else if (e.key === "Enter") {
      e.preventDefault();
      run(shown[selected]);
    }
  };

  return (
    <>
      <div className="flex items-center gap-2 border-b px-4">
        <Search className="h-4 w-4 flex-shrink-0 text-faint" aria-hidden="true" />
        <input
          autoFocus
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setIndex(0);
          }}
          onKeyDown={onKeyDown}
          placeholder="Cerca workspace, sessioni, task o azioni…"
          aria-label="Cerca o esegui un comando"
          aria-controls="palette-list"
          aria-activedescendant={shown[selected] ? `palette-${shown[selected].id}` : undefined}
          className="h-12 w-full bg-transparent text-[14px] outline-none placeholder:text-faint"
        />
      </div>
      <div id="palette-list" role="listbox" aria-label="Risultati" className="max-h-[380px] overflow-y-auto p-1.5">
        {shown.length === 0 && (
          <p className="px-2.5 py-2 text-[12px] text-faint">Nessun risultato per “{query.trim()}”</p>
        )}
        {shown.map((item, i) => (
          <div key={item.id}>
            {(i === 0 || shown[i - 1].group !== item.group) && (
              <div className="px-2.5 pb-1 pt-2 text-[11px] uppercase tracking-[0.06em] text-faint">{item.group}</div>
            )}
            <button
              type="button"
              id={`palette-${item.id}`}
              role="option"
              aria-selected={i === selected}
              tabIndex={-1}
              onMouseMove={() => i !== selected && setIndex(i)}
              onClick={() => run(item)}
              className={cn(
                "flex w-full items-center gap-2.5 rounded-md px-2.5 py-2 text-left text-[13px]",
                i === selected ? "bg-surface-2 text-foreground" : "text-text-secondary",
              )}
            >
              <span className="min-w-0 flex-1 truncate">{item.label}</span>
              {item.hint && <span className="flex-shrink-0 text-[11px] text-faint">{item.hint}</span>}
            </button>
          </div>
        ))}
      </div>
    </>
  );
}

/**
 * Palette dei comandi: si apre dal campo "Cerca o esegui un comando" della barra del titolo. Frecce per
 * scegliere, Invio per eseguire, Esc (o un clic fuori) per chiudere.
 */
export default function CommandPalette() {
  const open = useStore(uiStore, (s) => s.paletteOpen);
  return (
    <DialogPrimitive.Root open={open} onOpenChange={(next) => !next && closePalette()}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className="fixed inset-0 z-50 bg-[#05070a]/60" />
        <DialogPrimitive.Content
          aria-describedby={undefined}
          className="fixed left-1/2 top-[8vh] z-50 flex w-[min(600px,calc(100vw-32px))] -translate-x-1/2 flex-col overflow-hidden rounded-xl border border-border-strong bg-base shadow-[0_24px_60px_#000a]"
        >
          <DialogPrimitive.Title className="sr-only">Palette dei comandi</DialogPrimitive.Title>
          {open && <PaletteBody />}
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
