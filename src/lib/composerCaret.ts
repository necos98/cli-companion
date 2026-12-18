// Dove sta il cursore nel composer di ogni tab, anche quando il composer non è
// montato (chat nascosta dietro al terminale): la dettatura inserisce lì il testo. Puro.

/** Il campo di testo montato di un tab. */
export interface CaretField {
  read: () => number;
  /** Sposta il cursore; il testo nuovo può non essere ancora nel campo. */
  place: (caret: number) => void;
}

export function createComposerCarets() {
  const fields = new Map<string, CaretField>();
  const saved = new Map<string, number>();
  return {
    /** Collega il campo montato del tab; la disiscrizione ne ricorda il cursore. */
    attach: (tabId: string, field: CaretField): (() => void) => {
      fields.set(tabId, field);
      return () => {
        if (fields.get(tabId) !== field) return;
        saved.set(tabId, field.read());
        fields.delete(tabId);
      };
    },
    /** La posizione del cursore; `null` se il composer del tab non si è mai visto. */
    get: (tabId: string): number | null => fields.get(tabId)?.read() ?? saved.get(tabId) ?? null,
    place: (tabId: string, caret: number): void => {
      saved.set(tabId, caret);
      fields.get(tabId)?.place(caret);
    },
    forget: (tabId: string): void => {
      saved.delete(tabId);
    },
  };
}

/** I cursori dei composer dell'app. */
export const composerCarets = createComposerCarets();
