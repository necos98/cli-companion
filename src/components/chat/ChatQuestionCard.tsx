import type { ChatItem } from "../../lib/tauri";

type QuestionItem = Extract<ChatItem, { kind: "question" }>;

/** Domanda dell'agente: per ora si risponde nel terminale. */
export default function ChatQuestionCard({ item }: { item: QuestionItem }) {
  return (
    <div className="flex max-w-[92%] flex-col gap-1.5 rounded-lg border border-border-strong bg-surface px-3 py-2 text-sm">
      <p>{item.prompt}</p>
      {item.choices.length > 0 && (
        <ul className="list-disc pl-5 text-xs text-muted-foreground">
          {item.choices.map((choice, i) => (
            <li key={i}>{choice}</li>
          ))}
        </ul>
      )}
      <p className="text-[11px] text-faint">Rispondi nel terminale</p>
    </div>
  );
}
