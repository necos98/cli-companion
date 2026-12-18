import { useEffect, useState } from "react";
import type { TransferPlace } from "../../../bindings/TransferPlace";
import { errorMessage } from "../../../lib/errors";
import { IS_LINUX } from "../../../lib/platform";
import { EMPTY_LOCATION, locationOf } from "../../../lib/workspaceLocation";
import { Button } from "../../ui/button";
import { LocationKindToggle, LocationPathFields } from "../../workspace-location/LocationFields";
import { useWorkspaceLocation } from "../../workspace-location/useWorkspaceLocation";

interface Props {
  /** Cosa si sta scegliendo, per chi usa un lettore di schermo. */
  label: string;
  current: TransferPlace;
  /** Un rifiuto resta qui come errore. */
  onChoose: (place: TransferPlace) => void | Promise<void>;
  onCancel: () => void;
}

/** Scelta di una cartella sul posto, con gli stessi campi di "Cambia cartella". */
export default function FolderChooser({ label, current, onChoose, onCancel }: Props) {
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const loc = useWorkspaceLocation(true, setError);
  const { reset } = loc;
  const { kind, path, distro } = current;

  useEffect(() => {
    // Su Linux WSL non c'è: si parte da una cartella locale vuota.
    reset(IS_LINUX && kind === "wsl" ? EMPTY_LOCATION : locationOf({ kind, path, distro }));
  }, [reset, kind, path, distro]);

  const choose = async () => {
    setError(null);
    const choice = loc.choose();
    if (!choice.ok) {
      setError(choice.error);
      return;
    }
    setSaving(true);
    try {
      await onChoose(choice.location);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div role="group" aria-label={label} className="mt-2 flex flex-col gap-2.5 rounded-md border p-3">
      <LocationKindToggle loc={loc} />
      <LocationPathFields loc={loc} />
      {error && (
        <p role="alert" className="text-xs text-destructive">
          {error}
        </p>
      )}
      <div className="flex justify-end gap-2">
        <Button type="button" size="sm" variant="outline" onClick={onCancel}>
          Annulla
        </Button>
        <Button type="button" size="sm" disabled={saving} onClick={() => void choose()}>
          {saving ? "Controllo…" : "Usa questa cartella"}
        </Button>
      </div>
    </div>
  );
}
