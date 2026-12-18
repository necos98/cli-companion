import { memo, useEffect, useMemo, useRef, useState } from "react";
import { ChevronDown, ChevronRight, Loader2 } from "lucide-react";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { Switch } from "../ui/switch";
import { api } from "../../lib/tauri";
import type { RepoConfig, Workspace } from "../../lib/tauri";
import {
  configFromDraft,
  draftFromConfig,
  DEFAULT_E2E_TIMEOUT_MIN,
  draftIsSaved,
  MAX_E2E_TIMEOUT_MIN,
  MIN_E2E_TIMEOUT_MIN,
  repoRows,
} from "../../lib/repoConfig";
import type { RepoDraft } from "../../lib/repoConfig";
import { reconcileDraft, shouldPersist } from "../../lib/settingsSave";
import RepoE2eRun from "./RepoE2eRun";
import RepoLinkSection from "./RepoLinkSection";
import { Advanced, Section, SettingRow, useWorkspaceOp } from "./shared";

const areaClass =
  "w-full resize-y rounded-md border border-input bg-transparent px-2 py-1.5 font-mono text-[12px] outline-none placeholder:text-muted-foreground focus-visible:ring-1 focus-visible:ring-ring disabled:opacity-50";

const EMPTY: Record<string, RepoConfig> = {};

/** I campi di testo della bozza (tutti tranne l'interruttore). */
type TextField = Exclude<keyof RepoDraft, "remove_force">;

interface CardProps {
  workspaceId: string;
  repo: string;
  saved: RepoConfig | undefined;
  missing: boolean;
  /** Aperta all'inizio (c'è un solo repository). */
  startOpen: boolean;
}

/**
 * Scheda di un repository: si apre al bisogno e ha una bozza propria. Le modifiche si salvano da sole quando esci
 * da un campo (o cambi un interruttore), ma solo se la bozza è valida; altrimenti resta il motivo sotto i campi.
 */
const RepoCard = memo(function RepoCard({ workspaceId, repo, saved, missing, startOpen }: CardProps) {
  const { run } = useWorkspaceOp(workspaceId);
  const [open, setOpen] = useState(startOpen);
  const [draft, setDraft] = useState<RepoDraft>(() => draftFromConfig(saved));
  const [validation, setValidation] = useState<string | null>(null);

  // La bozza segue la configurazione salvata (altro workspace, salvataggio): per contenuto, cosi' un salvataggio
  // altrove non azzera le modifiche di questa scheda. Con lo stesso repository si riallineano solo i campi che non
  // si stanno scrivendo: un salvataggio che torna non cancella i caratteri battuti in un altro campo.
  const savedKey = JSON.stringify(saved ?? null);
  const scope = `${workspaceId}/${repo}`;
  const previous = useRef({ scope, draft: draftFromConfig(saved) });
  useEffect(() => {
    const before = previous.current;
    const next = draftFromConfig(saved);
    previous.current = { scope, draft: next };
    setDraft((d) => (scope === before.scope ? reconcileDraft(d, before.draft, next) : next));
    setValidation(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [scope, savedKey]);

  const setField = (key: TextField, value: string) => {
    setDraft((d) => ({ ...d, [key]: value }));
    setValidation(null);
  };

  /** Salva la bozza `next` se è valida e diversa da quella salvata. */
  const persist = (next: RepoDraft) => {
    const r = configFromDraft(next);
    setValidation(r.error);
    const config = r.config;
    if (config === null || !shouldPersist(true, !draftIsSaved(next, saved))) return;
    void run(() => api.setRepoConfig(workspaceId, repo, config));
  };
  const commit = () => persist(draft);

  const input = (key: TextField, label: string, placeholder: string, range?: { min: number; max: number }) => (
    <Input
      {...range}
      type={range ? "number" : undefined}
      aria-label={label}
      value={draft[key]}
      onChange={(e) => setField(key, e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") e.currentTarget.blur();
      }}
      placeholder={placeholder}
      className="h-8 font-mono text-[12px]"
    />
  );

  const area = (key: TextField, label: string, rows: number, placeholder: string) => (
    <textarea
      aria-label={label}
      value={draft[key]}
      onChange={(e) => setField(key, e.target.value)}
      onBlur={commit}
      rows={rows}
      spellCheck={false}
      placeholder={placeholder}
      className={areaClass}
    />
  );

  const Chevron = open ? ChevronDown : ChevronRight;

  return (
    <Section className="gap-0">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="flex w-full items-center gap-1.5 text-left"
      >
        <Chevron className="h-3.5 w-3.5" />
        <span className="font-mono text-[12px] font-semibold">{repo}</span>
        {missing && <span className="rounded border px-1 py-px text-[10px] text-destructive">non trovato</span>}
        {saved && <span className="rounded border px-1 py-px text-[10px] text-muted-foreground">configurato</span>}
      </button>
      {open && (
        <div className="flex flex-col pt-1">
          <SettingRow
            title="Comandi di setup"
            help="Uno per riga, in ordine, nel worktree appena creato. Se uno fallisce il task non parte (e al retry il setup si rifà): scrivili ripetibili."
            stack
          >
            {area("setup", "Comandi di setup", 3, 'docker exec -w "$CONTAINER_WORKTREE" svc composer dump-autoload')}
          </SettingRow>
          <SettingRow
            title="File da copiare nel worktree"
            help="Uno per riga, relativi al repository (es. configuration.php, vendor). Si copiano nel worktree nuovo solo se git li ignora e esistono; gli altri vengono saltati con un avviso."
            stack
          >
            {area("copy_ignored", "File ignorati da copiare", 3, "configuration.php\npublic/api/.env")}
          </SettingRow>

          <SettingRow
            title="Test E2E"
            help="Facoltativi: senza comando nessun task viene verificato. Il comando gira nella cartella del task e l’app legge il report JUnit; il server di sviluppo deve ascoltare sulla porta in CLI_COMPANION_E2E_PORT. Vale solo per i task marcati E2E."
            stack
          >
            <label className="flex flex-col gap-1 text-[11px] font-medium">
              Comando
              {input("e2e_command", "Comando E2E", "npx playwright test")}
            </label>
            <div className="flex flex-wrap gap-2">
              <label className="flex min-w-[12rem] flex-1 flex-col gap-1 text-[11px] font-medium">
                Report JUnit (relativo alla cartella del task)
                {input("e2e_junit", "Percorso del report JUnit", "e2e-results/junit.xml")}
              </label>
              <label className="flex w-32 flex-col gap-1 text-[11px] font-medium">
                Timeout (minuti)
                {input("e2e_timeout", "Timeout E2E in minuti", String(DEFAULT_E2E_TIMEOUT_MIN), {
                  min: MIN_E2E_TIMEOUT_MIN,
                  max: MAX_E2E_TIMEOUT_MIN,
                })}
              </label>
            </div>
            {saved?.e2e && <RepoE2eRun workspaceId={workspaceId} repo={repo} />}
          </SettingRow>

          <Advanced>
            <SettingRow title="Branch base" help="Vuoto: automatica (origin/HEAD).">
              <div className="w-60 max-w-full">{input("base_branch", "Branch base", "automatica")}</div>
            </SettingRow>
            <SettingRow title="Percorso nel container" help="Vuoto: i comandi non vedono $CONTAINER_WORKTREE.">
              <div className="w-60 max-w-full">
                {input("container_root", "Percorso nel container", "/var/www/html")}
              </div>
            </SettingRow>
            <SettingRow
              title="Comandi di pulizia"
              help="Uno per riga, nel worktree, prima di rimuoverlo quando il task passa a done. Un errore è solo un avviso."
              stack
            >
              {area("cleanup", "Comandi di pulizia", 2, 'docker exec svc rm -rf "$CONTAINER_WORKTREE/cache"')}
            </SettingRow>
            <SettingRow title="Rimuovi il worktree anche se sporco" help="Equivale a --force.">
              <Switch
                checked={draft.remove_force}
                onCheckedChange={(remove_force) => {
                  const next = { ...draft, remove_force };
                  setDraft(next);
                  persist(next);
                }}
                label="Rimuovi il worktree anche se sporco"
              />
            </SettingRow>
            {saved && (
              <SettingRow title="Configurazione" help="Toglie tutto quello che hai impostato per questo repository.">
                <Button
                  size="sm"
                  variant="outline"
                  onClick={() => void run(() => api.setRepoConfig(workspaceId, repo, null))}
                >
                  Rimuovi configurazione
                </Button>
              </SettingRow>
            )}
          </Advanced>

          {validation && <p className="pt-2 text-[11px] text-destructive">Non salvato: {validation}</p>}
        </div>
      )}
    </Section>
  );
});

interface Props {
  workspace: Workspace;
}

/**
 * Workspace › Repository: collegamento al repository remoto, setup e pulizia dei worktree, eseguiti dall'app, e test
 * E2E, per ogni repository.
 */
export default function RepoPage({ workspace }: Props) {
  const [detected, setDetected] = useState<string[] | null>(null);
  const [loading, setLoading] = useState(true);
  const [detectError, setDetectError] = useState<string | null>(null);
  // Cresce dopo un collegamento: una cartella senza Git ora può essere un repository.
  const [linkCount, setLinkCount] = useState(0);

  // Rilevamento in background: la pagina si apre subito.
  useEffect(() => {
    let cancelled = false;
    setDetected(null);
    setDetectError(null);
    setLoading(true);
    api
      .workspaceDetectRepos(workspace.id)
      .then((r) => !cancelled && setDetected(r))
      .catch((e) => !cancelled && setDetectError(String(e)))
      .finally(() => !cancelled && setLoading(false));
    return () => {
      cancelled = true;
    };
  }, [workspace.id, linkCount]);

  const repos = workspace.repos ?? EMPTY;
  const rows = useMemo(() => repoRows(detected, Object.keys(repos)), [detected, repos]);

  return (
    <div className="flex flex-col gap-3 pt-3.5">
      <RepoLinkSection key={workspace.id} workspace={workspace} onLinked={() => setLinkCount((n) => n + 1)} />
      {loading && (
        <p className="flex items-center gap-1.5 text-[11px] text-muted-foreground">
          <Loader2 className="h-3.5 w-3.5 animate-spin" /> Ricerca dei repository…
        </p>
      )}
      {detectError && <p className="text-[11px] text-destructive">Rilevamento non riuscito: {detectError}</p>}
      {!loading && !detectError && rows.length === 0 && (
        <p className="text-[11px] text-muted-foreground">Nessun repository git trovato nel workspace.</p>
      )}
      {rows.map((r) => (
        <RepoCard
          key={`${workspace.id}:${r.repo}`}
          workspaceId={workspace.id}
          repo={r.repo}
          saved={repos[r.repo]}
          missing={r.missing}
          startOpen={rows.length === 1}
        />
      ))}

      <Advanced label="Come funzionano i comandi">
        <div className="flex flex-col gap-1.5 py-2 text-[11px] text-muted-foreground">
          <p>
            I comandi girano nel worktree, con <span className="font-mono">sh -c</span> nei workspace WSL e{" "}
            <span className="font-mono">cmd /C</span> su Windows. Variabili disponibili:{" "}
            <span className="font-mono">$REPO</span> (cartella del repository),{" "}
            <span className="font-mono">$WORKTREE</span>, <span className="font-mono">$CONTAINER_WORKTREE</span>{" "}
            (percorso nel container, vuoto senza «Percorso nel container»), <span className="font-mono">$TASK_ID</span>,{" "}
            <span className="font-mono">$BRANCH</span>, <span className="font-mono">$BASE</span>. Su Windows si scrivono{" "}
            <span className="font-mono">%REPO%</span> ecc.
          </p>
          <p>
            Il setup parte solo sui worktree creati dall’app (consegna con un worktree per task); un worktree riusato
            dopo un retry non lo rifà, a meno che il setup precedente non fosse finito male. Ogni comando ha 10 minuti.
            La branch base ha la precedenza su origin/HEAD (modalità PR) e sulla branch corrente del checkout.
          </p>
        </div>
      </Advanced>
    </div>
  );
}
