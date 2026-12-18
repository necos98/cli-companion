import { useId } from "react";
import type { ChangeEvent } from "react";
import { chooseNothing, chooseOption, chooseOther } from "../../lib/chatQuestions";
import type { FieldDraft } from "../../lib/chatQuestions";
import type { QuestionField, TextFormat } from "../../lib/tauri";
import { Input } from "../ui/input";
import AnswerTextarea from "./AnswerTextarea";

interface Props {
  field: QuestionField;
  draft: FieldDraft;
  onChange: (draft: FieldDraft) => void;
}

const FORMAT_TYPE: Record<TextFormat, string> = { email: "email", uri: "url", date: "date" };
/** Oltre questa lunghezza ammessa un testo si scrive su più righe. */
const ONE_LINE_MAX = 200;

const OPTION =
  "flex cursor-pointer items-start gap-2.5 rounded-lg border border-border px-2.5 py-2 hover:bg-surface-2 has-[:checked]:border-primary/60 has-[:checked]:bg-surface-2 has-[:focus-visible]:ring-1 has-[:focus-visible]:ring-ring has-[:disabled]:cursor-default has-[:disabled]:opacity-60";
const MARK = "mt-[3px] h-3.5 w-3.5 flex-none accent-primary outline-none";

/** Le opzioni di una scelta: pulsanti radio o caselle del browser, quindi da tastiera come sempre. */
function Choice({ field, draft, onChange }: Props) {
  const name = useId();
  if (field.input.kind !== "choice") return null;
  const { options, multiple, free_text: freeText } = field.input;
  const mark = { type: multiple ? "checkbox" : "radio", name, className: MARK };
  return (
    <div className="flex flex-col gap-1.5">
      {options.map((option) => (
        <label key={option.value} className={OPTION}>
          <input
            {...mark}
            checked={draft.selected.includes(option.value)}
            onChange={() => onChange(chooseOption(field, draft, option.value))}
          />
          <span className="min-w-0 flex-1">
            <span className="block whitespace-pre-wrap break-words">{option.label}</span>
            {option.description && (
              <span className="mt-0.5 block whitespace-pre-wrap break-words text-xs text-text-secondary">
                {option.description}
              </span>
            )}
            {option.preview && (
              <span className="mt-1.5 block max-h-48 overflow-auto whitespace-pre rounded-md bg-background px-2.5 py-2 font-mono text-[11.5px] leading-relaxed">
                {option.preview}
              </span>
            )}
          </span>
        </label>
      ))}
      {!field.required && !multiple && (
        <label className={OPTION}>
          <input
            {...mark}
            checked={draft.selected.length === 0 && !draft.other}
            onChange={() => onChange(chooseNothing(draft))}
          />
          <span className="text-text-secondary">Nessuna risposta</span>
        </label>
      )}
      {freeText && (
        <label className={OPTION}>
          <input {...mark} checked={draft.other} onChange={() => onChange(chooseOther(field, draft))} />
          <span>Altro: scrivo io</span>
        </label>
      )}
      {freeText && draft.other && (
        <AnswerTextarea
          label="La tua risposta"
          placeholder="La tua risposta"
          value={draft.text}
          onChange={(text) => onChange({ ...draft, text })}
        />
      )}
    </div>
  );
}

/** Un testo o un numero. Un campo che sembra un segreto non si mostra e il browser non lo ricorda. */
function TextField({ field, draft, onChange }: Props) {
  const input = field.input;
  if (input.kind === "choice") return null;
  const text = input.kind === "text" ? input : null;
  const common = {
    value: draft.text,
    "aria-label": field.title ?? field.prompt,
    "aria-required": field.required,
    onChange: (e: ChangeEvent<HTMLInputElement>) => onChange({ ...draft, text: e.target.value }),
  };
  if (field.secret) return <Input {...common} type="password" autoComplete="new-password" spellCheck={false} />;
  if (text && !text.format && (text.max_length === null || text.max_length > ONE_LINE_MAX)) {
    return (
      <AnswerTextarea
        label={field.title ?? "La tua risposta"}
        value={draft.text}
        onChange={(value) => onChange({ ...draft, text: value })}
      />
    );
  }
  const type = text?.format ? FORMAT_TYPE[text.format] : "text";
  return <Input {...common} type={type} inputMode={text ? undefined : "decimal"} autoComplete="off" />;
}

/** Un campo con il suo titolo e il suo testo, che i lettori di schermo leggono come etichetta del gruppo. */
export default function QuestionFieldInput(props: Props) {
  const { field } = props;
  const optional = !field.required && <span className="text-text-secondary"> (facoltativo)</span>;
  return (
    <fieldset className="m-0 min-w-0 border-0 p-0">
      <legend className="mb-2 max-w-full p-0">
        {field.title && (
          <span className="mb-1 block text-[11.5px] font-medium text-text-secondary">
            {field.title}
            {optional}
          </span>
        )}
        <span className="block whitespace-pre-wrap break-words">
          {field.prompt}
          {!field.title && optional}
        </span>
        {field.input.kind === "choice" && field.input.multiple && (
          <span className="mt-0.5 block text-xs text-faint">Puoi scegliere più risposte.</span>
        )}
      </legend>
      {field.input.kind === "choice" ? <Choice {...props} /> : <TextField {...props} />}
    </fieldset>
  );
}
