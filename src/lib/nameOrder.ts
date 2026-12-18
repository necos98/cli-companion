// Ordine alfabetico dei nomi mostrati all'utente (workspace, gruppi, cartelle di progetto). Pura.

/** Ordine italiano, senza badare a maiuscole e accenti e con i numeri in ordine naturale ("sito 2" < "sito 10"). */
const names = new Intl.Collator("it", { sensitivity: "base", numeric: true });

export const compareNames = (a: string, b: string): number => names.compare(a, b);

/** Ordine fisso di chiavi uniche (id, percorsi), per decidere a parità di nome. */
export const compareKeys = (a: string, b: string): number => (a < b ? -1 : a > b ? 1 : 0);
