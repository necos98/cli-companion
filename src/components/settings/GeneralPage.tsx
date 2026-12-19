import { useMemo } from "react";
import { api } from "../../lib/tauri";
import { setGlobalLaunch, setShowUsage } from "../../app/actions/settings";
import { trackSave } from "../../app/actions/settingsSave";
import { declaresAny, enabledOf, onlyEnabled } from "../../lib/integrations";
import { unavailableDefaultLaunch } from "../../lib/launch";
import { usageLimitsNotices } from "../../lib/usage";
import { useStore } from "../../hooks/useStore";
import { configStore } from "../../stores/config";
import { Switch } from "../ui/switch";
import { SettingRow, rowSelectClass } from "./shared";
import AssistantSection from "./AssistantSection";
import DefaultLaunchOptions from "./DefaultLaunchOptions";
import DictationSection from "./DictationSection";
import VoiceSection from "./VoiceSection";
import NotifySoundsSection from "./NotifySoundsSection";
import UnavailableLaunchNotice from "./UnavailableLaunchNotice";

/** Contratti per cui l'interruttore dei limiti di utilizzo ha senso. */
const USAGE_CAPABILITIES = ["usage-limits", "session-usage"] as const;

/** App › Generale: avvio predefinito di “Nuova sessione”, limiti di utilizzo, assistente, dettatura e suoni delle notifiche. */
export default function GeneralPage() {
  const builtins = useStore(configStore, (s) => s.builtinLaunches);
  const bots = useStore(configStore, (s) => s.botLaunches);
  const shared = useMemo(() => [...builtins, ...bots], [builtins, bots]);
  const globalLaunch = useStore(configStore, (s) => s.globalLaunch);
  const integrations = useStore(configStore, (s) => s.integrations);
  const profiles = useStore(configStore, (s) => s.agentProfiles);
  const showUsage = useStore(configStore, (s) => s.showUsage);
  const unavailable = unavailableDefaultLaunch({}, shared, globalLaunch);
  const usageApplies = declaresAny(enabledOf(integrations), USAGE_CAPABILITIES);

  const changeLaunch = (value: string) =>
    void trackSave("salvataggio dell’avvio predefinito", async () => {
      const s = await api.setGlobalDefaultLaunch(value === "" ? null : value);
      setGlobalLaunch(s.default_launch);
    });

  const changeUsage = (value: boolean) =>
    void trackSave("salvataggio dei limiti di utilizzo", async () => {
      setShowUsage((await api.setShowUsage(value)).show_usage);
    });

  return (
    <div className="flex flex-col">
      <SettingRow title="Nuova sessione avvia" help="Il workspace può scegliere diversamente.">
        <select
          aria-label="Avvio predefinito"
          value={shared.some((b) => b.id === globalLaunch) ? (globalLaunch ?? "") : ""}
          onChange={(e) => changeLaunch(e.target.value)}
          className={rowSelectClass}
        >
          <option value="">Shell vuota</option>
          <DefaultLaunchOptions builtins={builtins} bots={bots} />
        </select>
      </SettingRow>
      {unavailable !== null && (
        <div className="border-b py-2.5">
          <UnavailableLaunchNotice launchId={unavailable} />
        </div>
      )}

      {usageApplies && (
        <SettingRow
          title="Limiti di utilizzo"
          help={
            <>
              In fondo alla sidebar, per ogni agente con abbonamento (limiti delle 5 ore e della settimana), e i token
              di ogni sessione.
              {usageLimitsNotices(onlyEnabled(profiles, integrations)).map((notice) => (
                <span key={notice} className="mt-1 block">
                  {notice}
                </span>
              ))}
            </>
          }
        >
          <Switch checked={showUsage} onCheckedChange={changeUsage} label="Limiti di utilizzo" />
        </SettingRow>
      )}

      <AssistantSection />
      <VoiceSection />
      <DictationSection />
      <NotifySoundsSection />
    </div>
  );
}
