interface Props {
  value: string;
  onChange: (text: string) => void;
  /** Nome per i lettori di schermo. */
  label: string;
  placeholder?: string;
}

/** Il testo di una risposta, su più righe. */
export default function AnswerTextarea({ value, onChange, label, placeholder }: Props) {
  return (
    <textarea
      rows={2}
      value={value}
      aria-label={label}
      placeholder={placeholder}
      onChange={(e) => onChange(e.target.value)}
      className="block w-full resize-y rounded-md border border-input bg-transparent px-3 py-2 text-[13px] leading-relaxed placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:opacity-50"
    />
  );
}
