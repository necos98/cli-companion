import { Loader2, Mic, Square } from "lucide-react";
import { pressDictationButton } from "../../app/actions/dictation";
import { microphone } from "../../app/microphone";
import { useStore } from "../../hooks/useStore";
import { dictationButton } from "../../lib/dictation";
import { cn } from "../../lib/utils";
import { dictationStore } from "../../stores/dictation";

interface Props {
  tabId: string;
  /** Il composer accetta testo. */
  writable: boolean;
  className: string;
}

/** Il microfono del composer: detta, ferma e trascrive, annulla. L'etichetta segue lo stato. */
export default function DictationButton({ tabId, writable, className }: Props) {
  const phase = useStore(dictationStore, (s) => s.phase);
  const status = useStore(dictationStore, (s) => s.status);
  const microphoneBusy = useStore(microphone.busy);
  const conversing = useStore(microphone.listening);
  const view = dictationButton({ tabId, phase, status, microphoneBusy, conversing, writable });
  return (
    <button
      type="button"
      className={cn(className, view.icon === "stop" && "text-destructive hover:text-destructive")}
      disabled={view.disabled}
      aria-label={view.label}
      title={view.title}
      onClick={() => pressDictationButton(tabId)}
    >
      {view.icon === "microphone" && <Mic className="h-4 w-4" aria-hidden="true" />}
      {view.icon === "stop" && <Square className="h-3.5 w-3.5 fill-current" aria-hidden="true" />}
      {view.icon === "busy" && <Loader2 className="h-4 w-4 animate-spin" aria-hidden="true" />}
    </button>
  );
}
