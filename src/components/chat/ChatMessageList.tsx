import { useLayoutEffect, useRef } from "react";
import type { ChatFeatures, ChatItem } from "../../lib/tauri";
import ChatItemRow from "./ChatItemRow";

/** Distanza dal fondo entro cui l'elenco e' considerato "in fondo" (px). */
const BOTTOM_TOLERANCE_PX = 48;

interface Props {
  tabId: string;
  order: readonly string[];
  byId: Readonly<Record<string, ChatItem>>;
  features: ChatFeatures | null;
}

/** Elenco dei messaggi: segue il fondo solo se l'utente non ha scorso verso l'alto. */
export default function ChatMessageList({ tabId, order, byId, features }: Props) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const atBottomRef = useRef(true);

  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (el && atBottomRef.current) el.scrollTop = el.scrollHeight;
  }, [order, byId]);

  return (
    <div
      ref={scrollRef}
      role="log"
      aria-label="Messaggi della chat"
      onScroll={(e) => {
        const el = e.currentTarget;
        atBottomRef.current = el.scrollHeight - el.scrollTop - el.clientHeight <= BOTTOM_TOLERANCE_PX;
      }}
      className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-4 py-3"
    >
      {order.map((id) => (
        <ChatItemRow key={id} tabId={tabId} item={byId[id]} features={features} />
      ))}
    </div>
  );
}
