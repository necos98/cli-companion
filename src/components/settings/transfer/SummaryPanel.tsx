import type { TransferImportSummary } from "../../../bindings/TransferImportSummary";
import { summaryLines } from "../../../lib/transfer";
import { transferStore } from "../../../stores/transfer";
import { Button } from "../../ui/button";
import { Panel, TextList } from "./parts";

/** Com'è andato l'import e cosa resta da fare a mano. */
export default function SummaryPanel({ summary }: { summary: TransferImportSummary }) {
  const lines = summaryLines(summary);
  return (
    <Panel title="Configurazione importata">
      <TextList label="Cosa è cambiato" items={lines.length > 0 ? lines : ["Nessun workspace nuovo"]} />
      <TextList label="Da sapere" items={summary.notices} tone="attention" />
      <TextList
        label="Code messe in pausa: riavviale dopo aver controllato comandi e permessi"
        items={summary.paused}
        tone="attention"
      />
      <TextList label="Cosa fare adesso" items={summary.todo} />
      <p className="mt-3 text-[12px] text-muted-foreground">
        La configurazione di prima è in <span className="break-all font-mono">{summary.backup}</span>
      </p>
      <div className="mt-3 flex justify-end">
        <Button type="button" size="sm" variant="outline" onClick={transferStore.closed}>
          Chiudi
        </Button>
      </div>
    </Panel>
  );
}
