import type { FileView } from "../../lib/fileViews";
import { selectClass } from "../settings/shared";

interface FileViewSelectProps {
  views: readonly FileView[];
  /** Id della vista scelta. */
  value: string;
  onChange: (id: string) => void;
}

/** Selettore "Vista": il checkout di un repository oppure il worktree di un task attivo. */
export default function FileViewSelect({ views, value, onChange }: FileViewSelectProps) {
  return (
    <div className="flex flex-shrink-0 border-b px-2 py-1.5">
      <select
        aria-label="Vista"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        className={`${selectClass} h-7 w-full text-[11px]`}
      >
        {views.map((view) => (
          <option key={view.id} value={view.id}>
            {view.label}
          </option>
        ))}
      </select>
    </div>
  );
}
