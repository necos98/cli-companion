import { api } from "../lib/tauri";
import { report } from "../lib/errors";
import { BOT_RESTORE_FAILED, botRestoreNotice, botRestoreTargets } from "../lib/botLaunch";
import type { TabEntry } from "../stores/tabs";

/**
 * Prima di aprire i tab ripristinati di un Bot, chiede al backend di rimettere
 * il loro ambiente (es. il modello di OpenCode): `pty_spawn` lo applica una
 * volta sola. Un tab che non si riesce a ripristinare per intero riparte
 * comunque; restituisce l'avviso per l'utente, `null` se è andato tutto bene.
 */
export async function stageBotRestoreEnvs(tabs: readonly TabEntry[]): Promise<string | null> {
  const warnings = await Promise.all(
    botRestoreTargets(tabs.filter((tab) => !tab.pendingLaunch)).map(async (target) => {
      try {
        const settings = tabs.find((tab) => tab.key === target.tabId)?.launchSettings;
        const restored = await api.botRestoreEnv(
          target.workspaceId,
          target.botId,
          target.agentId,
          target.tabId,
          settings,
        );
        return restored.warning;
      } catch (e) {
        report("ripristino dell'ambiente di un Bot", e);
        return BOT_RESTORE_FAILED;
      }
    }),
  );
  return botRestoreNotice(warnings);
}

/**
 * Come `stageBotRestoreEnvs` per i tab ripristinati con un avvio integrato di
 * un agente: il backend rimette l'ambiente Headroom, se serve, e annuncia il
 * lancio all'agente (che può prepararsi per la chat). Restituisce l'avviso per
 * l'utente, `null` se non c'è nulla da dire.
 */
export async function stageBuiltinRestoreEnvs(tabs: readonly TabEntry[]): Promise<string | null> {
  const warnings = await Promise.all(
    tabs
      .filter((t) => !t.pendingLaunch && t.launchId?.startsWith("builtin:") && t.agentId !== undefined)
      .map(async (t) => {
        let warning: string | null = null;
        try {
          warning = await api.headroomStageEnv(t.workspaceId, t.agentId!, t.key);
        } catch (e) {
          report("ripristino dell'ambiente Headroom", e);
        }
        if (t.launchSettings) {
          await api.chatInteractiveCommand(t.agentId!, t.launchSettings, t.key).catch((e) => {
            report("ripristino delle impostazioni della chat", e);
            warning ??= "Non è stato possibile ripristinare il modello e il ragionamento della chat.";
          });
        }
        await api.chatStageLaunch(t.agentId!, t.key).catch((e) => report("ripristino della chat", e));
        return warning;
      }),
  );
  return botRestoreNotice(warnings);
}
