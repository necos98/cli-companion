import type { ReactNode } from "react";
import { CircleHelp } from "lucide-react";
import { statusLegend } from "../../lib/status";
import { ACTIVITY_LEGEND } from "../../lib/workspaceActivity";
import ActivityDot from "../ActivityDot";
import StatusDot from "../StatusDot";
import { DropdownMenu, DropdownMenuContent, DropdownMenuLabel, DropdownMenuTrigger } from "../ui/dropdown-menu";
import { ICON_BTN } from "./styles";

const LEGEND = statusLegend();

const TITLE = "text-[11px] font-medium uppercase tracking-[0.07em] text-faint";

/** Una voce: pallino, parola e spiegazione. */
function LegendItem({ dot, word, hint }: { dot: ReactNode; word: string; hint: string }) {
  return (
    <li className="flex items-start gap-[11px] px-2.5 py-1.5">
      {dot}
      <span className="min-w-0 text-[13px]">
        <b className="block font-medium text-foreground">{word}</b>
        <small className="block text-[11.5px] text-faint">{hint}</small>
      </span>
    </li>
  );
}

/**
 * Icona "?" nel piede della sidebar: cosa significano i pallini dei workspace (appena finito, al lavoro, finito
 * da poco) e quelli di sessioni e task (al lavoro, aspetta te, ferma, finita, fallita).
 */
export default function StatusLegend() {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button
          type="button"
          aria-label="Legenda degli stati"
          title="Cosa significano i pallini"
          className={`${ICON_BTN} h-[30px] w-[30px]`}
        >
          <CircleHelp />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        side="top"
        align="end"
        className="max-h-(--radix-dropdown-menu-content-available-height) w-[290px] overflow-y-auto p-1"
      >
        <DropdownMenuLabel className={TITLE}>Pallini dei workspace</DropdownMenuLabel>
        <ul className="m-0 flex list-none flex-col p-0">
          {ACTIVITY_LEGEND.map(({ state, word, hint }) => (
            <LegendItem
              key={state}
              dot={<ActivityDot state={state} label={word} className="mt-[5px]" />}
              word={word}
              hint={hint}
            />
          ))}
        </ul>
        <DropdownMenuLabel className={`${TITLE} mt-1 border-t pt-2.5`}>Pallini di sessioni e task</DropdownMenuLabel>
        <ul className="m-0 flex list-none flex-col p-0">
          {LEGEND.map(({ tone, word, hint }) => (
            <LegendItem
              key={tone}
              dot={<StatusDot tone={tone} label={word} className="mt-[5px]" />}
              word={word}
              hint={hint}
            />
          ))}
        </ul>
        <p className="m-0 border-t px-2.5 pb-1.5 pt-2 text-[11.5px] text-faint">
          Ciò che aspetta te o è fallito si raccoglie in "In attesa di te".
        </p>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
