import { useId, useState } from "react";
import type { FormEvent } from "react";
import { connectTelegram } from "../../../app/actions/telegram";
import { Button } from "../../ui/button";
import { Input } from "../../ui/input";

/** Inserimento del token: si svuota appena il bot è collegato e non si mostra mai. */
export default function TokenForm() {
  const inputId = useId();
  const [token, setToken] = useState("");
  const [connecting, setConnecting] = useState(false);

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    setConnecting(true);
    if (await connectTelegram(token)) setToken("");
    setConnecting(false);
  };

  return (
    <form onSubmit={(e) => void submit(e)} className="flex flex-col gap-1.5">
      <label htmlFor={inputId} className="text-[12px] font-medium">
        Token del bot
      </label>
      <div className="flex flex-wrap items-center gap-2">
        <Input
          id={inputId}
          type="password"
          autoComplete="off"
          spellCheck={false}
          placeholder="123456:ABC…"
          value={token}
          disabled={connecting}
          onChange={(e) => setToken(e.target.value)}
          className="h-8 w-80 max-w-full font-mono text-[12px]"
        />
        <Button type="submit" size="sm" disabled={connecting || token.trim() === ""}>
          {connecting ? "Verifica in corso…" : "Collega"}
        </Button>
      </div>
      <p className="max-w-[58ch] text-[12px] text-muted-foreground">
        Il token resta nel portachiavi del sistema. Chi lo possiede controlla il bot: non condividerlo.
      </p>
    </form>
  );
}
