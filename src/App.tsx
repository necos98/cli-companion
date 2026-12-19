import AppDialogs from "./components/AppDialogs";
import AppSidebar from "./components/AppSidebar";
import TitleBar from "./components/TitleBar";
import AssistantPanel from "./components/assistant/AssistantPanel";
import MainArea from "./components/shell/MainArea";
import { useAppEvents } from "./hooks/useAppEvents";
import { useBackgroundChecks } from "./hooks/useBackgroundChecks";
import { useBoardsSync, useTaskNotify } from "./hooks/useBoards";
import { useProjectSync } from "./hooks/useProject";
import { useFaviconSync } from "./hooks/useFaviconSync";
import { useGitIdentitySync } from "./hooks/useGitIdentitySync";
import { useGitSync } from "./hooks/useGitSync";
import { useFrontendReady } from "./hooks/useFrontendReady";
import { useInitialData } from "./hooks/useInitialData";
import { useIntegrationsSync } from "./hooks/useIntegrations";
import { useLaunchesSync } from "./hooks/useLaunchesSync";
import { useSessionPersistence } from "./hooks/useSessionPersistence";
import { useShortcuts } from "./hooks/useShortcuts";
import { useStoreWarnings } from "./hooks/useStoreWarnings";
import { useUsagePolling } from "./hooks/useUsage";

/**
 * Composizione dell'app: lo stato vive negli archivi (`src/stores`), le azioni
 * in `src/app`, e ogni componente legge da sé ciò che mostra. Qui si avviano
 * solo i processi di fondo e si dispongono le aree: barra del titolo con la
 * ricerca, sidebar (Home, In attesa di te, workspace → sessioni, limiti), area
 * principale e, se aperto, il pannello dell'assistente. Niente barra di stato.
 */
export default function App() {
  useInitialData();
  useIntegrationsSync();
  useLaunchesSync();
  useStoreWarnings();
  useBoardsSync();
  useProjectSync();
  useGitSync();
  useGitIdentitySync();
  useFaviconSync();
  useTaskNotify();
  useUsagePolling();
  useSessionPersistence();
  useShortcuts();
  useBackgroundChecks();
  // Il backend parte solo a sessione ripristinata e ascoltatori registrati.
  useFrontendReady(useAppEvents());

  return (
    <div className="flex h-screen flex-col">
      <TitleBar />
      <div className="flex min-h-0 flex-1">
        <AppSidebar />
        <MainArea />
        <AssistantPanel />
      </div>
      <AppDialogs />
    </div>
  );
}
