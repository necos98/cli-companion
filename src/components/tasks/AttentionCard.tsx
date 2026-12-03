import { AlertTriangle, MessageCircleQuestion } from "lucide-react";
import type { Task } from "../../lib/board";
import { attentionInfo } from "../../lib/needsYou";
import type { BotImage } from "../../lib/bots";
import { cn } from "@/lib/utils";
import BotAvatar from "../BotAvatar";

interface AttentionCardProps {
  task: Task;
  /** Domanda del worker (blu, decide l'utente) invece di semplice attenzione (arancione). */
  question: boolean;
  /** Nome del bot del tab del worker (se la funzione e' attiva). */
  bot?: string;
  botImage?: BotImage;
  /** Porta al terminale del worker, o al Tasks Manager se il task non ha un tab. */
  onGo: () => void;
}

/** Card di un task in corso che aspetta l'utente: tipo, bot, titolo, testo disponibile e "Vai al terminale". */
export default function AttentionCard({ task, question, bot, botImage, onGo }: AttentionCardProps) {
  const Icon = question ? MessageCircleQuestion : AlertTriangle;
  const info = attentionInfo(task);
  const tone = question ? "text-primary" : "text-status-attention";
  return (
    <article
      aria-label={task.title}
      className={cn(
        "flex w-full min-w-0 flex-col gap-1.5 rounded-lg border bg-surface px-2.5 py-2",
        question ? "border-primary/45" : "border-status-attention/45",
      )}
    >
      <div className={cn("flex min-w-0 items-center gap-1.5 text-[11px] font-semibold", tone)}>
        <Icon className="h-3.5 w-3.5 flex-shrink-0" aria-hidden="true" />
        <span className="flex-shrink-0">{info.label}</span>
        {bot && (
          <>
            <span aria-hidden="true">·</span>
            <BotAvatar name={bot} size={14} image={botImage} />
            <span className="truncate uppercase">{bot}</span>
          </>
        )}
      </div>
      <div className="line-clamp-2 break-words text-[13px] font-medium">{task.title}</div>
      {info.text && (
        <p
          className={cn(
            "line-clamp-3 break-words rounded-[5px] border bg-base px-1.5 py-0.5 text-[11px] text-text-secondary",
            !question && "font-mono",
          )}
        >
          {info.text}
        </p>
      )}
      {info.options.length > 0 && (
        <p className="truncate text-[11px] text-muted-foreground" title={info.options.join(" · ")}>
          {info.options.join(" · ")}
        </p>
      )}
      <button
        type="button"
        onClick={onGo}
        className="flex h-7 items-center justify-center rounded-md border border-border-strong text-xs transition-colors hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
      >
        {task.session ? "Vai al terminale →" : "Apri nel Tasks Manager →"}
      </button>
    </article>
  );
}
