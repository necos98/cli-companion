import { useCallback, useEffect, useRef, useState } from "react";
import {
  attachmentPreview,
  clipboardImage,
  discardStaged,
  pickAttachmentPaths,
  stageBlob,
  stagePath,
} from "../../app/actions/chat";
import { attachmentRejection, isPreviewableImage } from "../../lib/chatAttachments";
import type { ComposerAttachment } from "../../lib/chatAttachments";
import { chatDrafts } from "../../lib/chatDrafts";
import type { ComposerDraft } from "../../lib/chatDrafts";
import { errorMessage, report } from "../../lib/errors";
import type { Attachment } from "../../lib/tauri";

let nextKey = 0;
const newKey = () => `local-${Date.now()}-${++nextKey}`;

/** Il nome di un percorso scelto con il dialog (anche Windows). */
const baseName = (path: string) => path.split(/[\\/]/).pop() || path;

/**
 * La bozza del composer di un tab (testo, allegati, scelte di modello e
 * ragionamento): sta in `chatDrafts`, cosi' sopravvive al passaggio al
 * terminale. Gli allegati si caricano nello staging appena aggiunti; un
 * caricamento che finisce a composer smontato aggiorna comunque la bozza.
 */
export function useComposerDraft(tabId: string) {
  const [draft, setDraft] = useState<ComposerDraft>(() => chatDrafts.get(tabId));
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    setDraft(chatDrafts.get(tabId));
    return () => {
      mounted.current = false;
    };
  }, [tabId]);

  const update = useCallback(
    (change: (d: ComposerDraft) => ComposerDraft) => {
      const next = chatDrafts.update(tabId, change);
      if (mounted.current) setDraft(next);
    },
    [tabId],
  );

  const patchAttachment = useCallback(
    (key: string, patch: Partial<ComposerAttachment>) =>
      update((d) => ({ ...d, attachments: d.attachments.map((a) => (a.key === key ? { ...a, ...patch } : a)) })),
    [update],
  );

  /** Aggiunge un allegato e lo carica; se il composer non lo vuole piu' (tolto nel frattempo) lo toglie dallo staging. */
  const addOne = useCallback(
    (initial: Omit<ComposerAttachment, "key" | "status">, upload: () => Promise<Attachment>) => {
      const key = newKey();
      const rejection = attachmentRejection(chatDrafts.get(tabId).attachments.length, initial);
      if (rejection) {
        report("allegato", rejection, { notify: true });
        return;
      }
      update((d) => ({ ...d, attachments: [...d.attachments, { ...initial, key, status: "uploading" }] }));
      upload().then(
        (staged) => {
          const still = chatDrafts.get(tabId).attachments.some((a) => a.key === key);
          if (!still) {
            discardStaged([staged.id]);
            return;
          }
          patchAttachment(key, {
            status: "ready",
            id: staged.id,
            name: staged.name,
            mime: staged.mime,
            size: staged.size,
          });
          if (!initial.previewUrl && isPreviewableImage(staged.mime)) {
            attachmentPreview(null, staged.id).then(
              (url) => patchAttachment(key, { previewUrl: url }),
              () => undefined,
            );
          }
        },
        (e) => patchAttachment(key, { status: "error", error: errorMessage(e) }),
      );
    },
    [tabId, update, patchAttachment],
  );

  /** File incollati o trascinati. */
  const addFiles = useCallback(
    (files: readonly File[]) => {
      for (const file of files) {
        const mime = file.type || "application/octet-stream";
        const previewUrl = isPreviewableImage(mime) ? URL.createObjectURL(file) : undefined;
        addOne({ name: file.name || "allegato", size: file.size, mime, previewUrl }, () =>
          stageBlob(file.name || "allegato", file),
        );
      }
    },
    [addOne],
  );

  /** "Carica file o immagini": il dialog del sistema. */
  const pickFiles = useCallback(async () => {
    try {
      const paths = await pickAttachmentPaths();
      for (const path of paths) {
        addOne({ name: baseName(path), size: 0, mime: "application/octet-stream" }, () => stagePath(path));
      }
    } catch (e) {
      report("scelta dei file", e, { notify: true });
    }
  }, [addOne]);

  /** "Incolla screenshot": l'immagine negli appunti. */
  const pasteScreenshot = useCallback(async () => {
    const image = await clipboardImage();
    if (!image) {
      report("incolla screenshot", "Negli appunti non c'è un'immagine", { notify: true });
      return;
    }
    addOne(
      { name: image.name, size: image.blob.size, mime: "image/png", previewUrl: URL.createObjectURL(image.blob) },
      () => stageBlob(image.name, image.blob),
    );
  }, [addOne]);

  const remove = useCallback(
    (key: string) => {
      const target = chatDrafts.get(tabId).attachments.find((a) => a.key === key);
      if (!target) return;
      if (target.previewUrl?.startsWith("blob:")) URL.revokeObjectURL(target.previewUrl);
      if (target.id) discardStaged([target.id]);
      update((d) => ({ ...d, attachments: d.attachments.filter((a) => a.key !== key) }));
    },
    [tabId, update],
  );

  const setText = useCallback((text: string) => update((d) => ({ ...d, text })), [update]);

  /** Dopo un invio riuscito: via testo e allegati inviati (gli altri restano). */
  const clearSent = useCallback(
    (sentText: string, sentIds: readonly string[]) =>
      update((d) => {
        for (const a of d.attachments) {
          if (a.id && sentIds.includes(a.id) && a.previewUrl?.startsWith("blob:")) URL.revokeObjectURL(a.previewUrl);
        }
        return {
          ...d,
          text: d.text === sentText ? "" : d.text,
          attachments: d.attachments.filter((a) => !a.id || !sentIds.includes(a.id)),
        };
      }),
    [update],
  );

  return { draft, update, setText, addFiles, pickFiles, pasteScreenshot, remove, clearSent };
}
