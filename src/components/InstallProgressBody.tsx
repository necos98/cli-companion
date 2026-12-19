import { formatSize } from "../lib/chatAttachments";
import type { InstallProgress } from "../bindings/InstallProgress";

/** A che punto è un download con consenso: la fase, la barra, i byte. */
export default function InstallProgressBody({ progress }: { progress: InstallProgress | null }) {
  const percent = progress ? Math.floor((progress.done_bytes / progress.total_bytes) * 100) : 0;
  return (
    <>
      <p role="status" className="text-[13px]">
        {progress?.step === "verifying" ? "Controllo dei file…" : "Download in corso…"}
      </p>
      <div
        role="progressbar"
        aria-label="Avanzamento del download"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={percent}
        className="h-2 overflow-hidden rounded-full bg-muted"
      >
        <div className="h-full bg-primary transition-[width]" style={{ width: `${percent}%` }} />
      </div>
      {progress && (
        <p className="text-[12px] tabular-nums text-muted-foreground">
          {formatSize(progress.done_bytes)} di {formatSize(progress.total_bytes)} · {percent}%
        </p>
      )}
    </>
  );
}
