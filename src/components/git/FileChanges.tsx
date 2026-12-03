import type { GitFileChange } from "../../bindings/GitFileChange";
import type { GitFileStatus } from "../../bindings/GitFileStatus";
import { cn } from "@/lib/utils";

const STATUS_CLASS: Record<GitFileStatus, string> = {
  A: "text-status-finished",
  M: "text-status-running",
  D: "text-destructive",
  R: "text-primary",
};

const STATUS_LABEL: Record<GitFileStatus, string> = {
  A: "aggiunto",
  M: "modificato",
  D: "rimosso",
  R: "rinominato",
};

interface FileChangesProps {
  files: readonly GitFileChange[];
  selectedPath: string | null;
  onSelect: (path: string) => void;
}

/** File toccati da un commit, con le righe aggiunte e tolte; un clic sceglie quello di cui vedere il diff. */
export default function FileChanges({ files, selectedPath, onSelect }: FileChangesProps) {
  return (
    <ul className="m-0 flex list-none flex-col p-0" aria-label="File cambiati">
      {files.map((file) => {
        const selected = file.path === selectedPath;
        return (
          <li key={file.path}>
            <button
              type="button"
              aria-pressed={selected}
              title={file.old_path ? `${file.old_path} → ${file.path}` : file.path}
              onClick={() => onSelect(file.path)}
              className={cn(
                "flex w-full min-w-0 items-center gap-1.5 rounded px-1.5 py-0.5 text-left font-mono text-[10.5px] hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring",
                selected && "bg-surface-2",
              )}
            >
              <span className={cn("w-3 flex-shrink-0 font-semibold", STATUS_CLASS[file.status])} aria-hidden="true">
                {file.status}
              </span>
              <span className="sr-only">{STATUS_LABEL[file.status]}</span>
              <span className="min-w-0 flex-1 truncate text-foreground">{file.path}</span>
              {file.binary ? (
                <span className="flex-shrink-0 text-faint">binario</span>
              ) : (
                <span className="flex flex-shrink-0 gap-1">
                  <span className="text-status-finished">
                    <span aria-hidden="true">+</span>
                    <span className="sr-only">aggiunte </span>
                    {file.additions}
                  </span>
                  <span className="text-destructive">
                    <span aria-hidden="true">−</span>
                    <span className="sr-only">rimosse </span>
                    {file.deletions}
                  </span>
                </span>
              )}
            </button>
          </li>
        );
      })}
    </ul>
  );
}
