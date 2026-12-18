import { useEffect, useLayoutEffect, useRef } from "react";
import type { RefObject } from "react";
import { cancelDictation, watchDictationTab } from "../../app/actions/dictation";
import { composerCarets } from "../../lib/composerCaret";
import { useStore } from "../../hooks/useStore";
import { dictationStore } from "../../stores/dictation";

/**
 * Finché il composer del tab è in vista il microfono può restare aperto; quando
 * sparisce (altra vista, altro tab) la registrazione si ferma e si trascrive.
 */
export function useDictationVisibility(tabId: string, visible: boolean): void {
  useEffect(() => {
    if (!visible) return;
    return watchDictationTab(tabId);
  }, [tabId, visible]);
}

/** Il campo del composer dice dove inserire il testo dettato e, dopo, riceve il cursore. */
export function useDictationCaret(tabId: string, input: RefObject<HTMLTextAreaElement | null>, text: string): void {
  const pending = useRef<number | null>(null);

  useLayoutEffect(() => {
    const el = input.current;
    if (!el) return;
    // Un composer rimontato riprende il cursore da dov'era; uno nuovo lo mette in fondo alla bozza.
    const start = composerCarets.get(tabId) ?? el.value.length;
    el.setSelectionRange(start, start);
    return composerCarets.attach(tabId, {
      read: () => el.selectionEnd,
      place: (caret) => {
        pending.current = caret;
      },
    });
  }, [tabId, input]);

  // Il cursore si sposta quando il testo nuovo è nel campo; il focus torna qui solo se l'utente non è altrove.
  useLayoutEffect(() => {
    const el = input.current;
    const caret = pending.current;
    if (!el || caret === null) return;
    pending.current = null;
    el.setSelectionRange(caret, caret);
    const focused = document.activeElement;
    if (focused === document.body || el.parentElement?.contains(focused)) el.focus();
  }, [input, text]);
}

/**
 * Esc annulla la dettatura del tab e non arriva all'agente. Si ascolta prima di
 * tutti, ma vale solo nel composer o senza focus: negli altri pannelli Esc resta loro.
 */
export function useDictationEscape(tabId: string, input: RefObject<HTMLTextAreaElement | null>): void {
  const dictating = useStore(dictationStore, (s) => s.phase.kind !== "idle" && s.phase.tabId === tabId);
  useEffect(() => {
    if (!dictating) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.isComposing) return;
      const target = e.target as Node;
      if (target !== document.body && !input.current?.parentElement?.contains(target)) return;
      e.preventDefault();
      e.stopPropagation();
      cancelDictation();
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [dictating, input]);
}
