/** Perché una risposta non è partita, accanto ai suoi comandi. */
export default function ReplyError({ text }: { text: string | null }) {
  if (!text) return null;
  return (
    <p role="alert" className="m-0 break-words text-xs text-destructive">
      {text}
    </p>
  );
}
