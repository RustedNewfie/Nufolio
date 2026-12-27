import type { EpubBook, OpfDocument } from './epubEngine';

export interface UndoState {
  book: EpubBook | null;
  history: EpubBook[];
}

export interface ShortcutGuardInput {
  key: string;
  metaKey: boolean;
  ctrlKey: boolean;
  shiftKey: boolean;
  targetTagName?: string | null;
  isContentEditable?: boolean;
  hasBook: boolean;
  hasUndo: boolean;
  saving: boolean;
  modalOpen: boolean;
}

export type EditorShortcut = 'open' | 'save' | 'save-as' | 'undo' | null;

/**
 * Pure shortcut guard shared by EInkEditorPreview and unit tests (UX-02, UX-03).
 * Blocks editor shortcuts during active saves or when any modal dialog is open,
 * and avoids stealing undo from text inputs or contentEditable elements.
 */
export function resolveEditorShortcut(input: ShortcutGuardInput): EditorShortcut {
  if (input.saving || input.modalOpen) return null;
  if (!(input.metaKey || input.ctrlKey)) return null;

  const key = input.key.toLowerCase();
  if (key === 'o' && !input.shiftKey) return 'open';
  if (key === 's' && input.shiftKey) return input.hasBook ? 'save-as' : null;
  if (key === 's') return input.hasBook ? 'save' : null;
  if (key === 'z' && !input.shiftKey) {
    const tag = (input.targetTagName ?? '').toUpperCase();
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || input.isContentEditable) {
      return null;
    }
    return input.hasUndo ? 'undo' : null;
  }
  return null;
}

/**
 * Appends a pre-edit snapshot to the undo stack, coalescing consecutive edits
 * that share the same non-null `coalesceKey` within one focus session (UX-05).
 */
export function applyCoalescedMutation(
  prev: UndoState,
  mutate: (book: EpubBook) => EpubBook,
  maxSteps: number,
  activeCoalesceKey: string | null,
  nextCoalesceKey: string | null,
): { state: UndoState; coalesceKey: string | null } {
  if (!prev.book) return { state: prev, coalesceKey: activeCoalesceKey };
  const nextBook: EpubBook = { ...mutate(prev.book), dirty: true };
  const shouldCoalesce =
    nextCoalesceKey !== null &&
    activeCoalesceKey !== null &&
    nextCoalesceKey === activeCoalesceKey;

  if (shouldCoalesce) {
    return {
      state: { book: nextBook, history: prev.history },
      coalesceKey: nextCoalesceKey,
    };
  }
  return {
    state: {
      book: nextBook,
      history: [...prev.history.slice(-(maxSteps - 1)), prev.book],
    },
    coalesceKey: nextCoalesceKey,
  };
}

/**
 * Updates or creates the EPUB subtitle entry and its `title-type` refinement,
 * and removes both cleanly when cleared to whitespace (UX-20).
 */
export function setSubtitleInOpf(opf: OpfDocument, rawValue: string): OpfDocument {
  const main = opf.metadata.find((m) => m.kind === 'dc' && m.name === 'dc:title');
  const sub = opf.metadata.find(
    (m) => m.kind === 'dc' && m.name === 'dc:title' && m.uid !== main?.uid,
  );

  if (!rawValue.trim()) {
    if (!sub) return opf;
    const subId = sub.attrs.id;
    return {
      ...opf,
      metadata: opf.metadata.filter(
        (m) =>
          m.uid !== sub.uid &&
          !(
            subId &&
            m.kind === 'meta' &&
            m.attrs.property === 'title-type' &&
            m.attrs.refines === `#${subId}`
          ),
      ),
    };
  }

  if (sub) {
    return {
      ...opf,
      metadata: opf.metadata.map((m) => (m.uid === sub.uid ? { ...m, value: rawValue } : m)),
    };
  }

  const uid = opf.nextUid;
  const subId = 'title-sub';
  return {
    ...opf,
    nextUid: uid + 2,
    metadata: [
      ...opf.metadata,
      {
        uid,
        kind: 'dc',
        name: 'dc:title',
        value: rawValue,
        attrs: { id: subId },
      },
      {
        uid: uid + 1,
        kind: 'meta',
        name: 'meta',
        value: 'subtitle',
        attrs: {
          refines: `#${subId}`,
          property: 'title-type',
        },
      },
    ],
  };
}

/**
 * Replaces `dc:subject` entries while reusing existing UIDs for unchanged tags
 * so editing or reordering subjects doesn't churn `nextUid` unnecessarily (UX-20).
 */
export function syncSubjectsInOpf(opf: OpfDocument, rawCsv: string): OpfDocument {
  const parts = rawCsv
    .split(',')
    .map((s) => s.trim())
    .filter(Boolean);

  const existingSubjects = opf.metadata.filter((m) => m.kind === 'dc' && m.name === 'dc:subject');
  const existingValues = existingSubjects.map((m) => m.value);
  if (
    existingValues.length === parts.length &&
    existingValues.every((v, i) => v === parts[i])
  ) {
    return opf;
  }

  const kept = opf.metadata.filter((m) => !(m.kind === 'dc' && m.name === 'dc:subject'));
  const pool = [...existingSubjects];
  let nextUid = opf.nextUid;

  const updated = parts.map((val) => {
    const reuseIdx = pool.findIndex((entry) => entry.value === val);
    if (reuseIdx >= 0) {
      return pool.splice(reuseIdx, 1)[0];
    }
    return {
      uid: nextUid++,
      kind: 'dc' as const,
      name: 'dc:subject',
      value: val,
      attrs: {},
    };
  });

  return {
    ...opf,
    metadata: [...kept, ...updated],
    nextUid,
  };
}

/**
 * Validates and normalizes Save As filename input (UX-25, UX2-04).
 * Rejects empty/dot-only basenames (e.g. ".epub", "..epub") and cross-platform
 * invalid filename characters.
 */
export function normalizeSaveAsFilename(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (/[<>:"/\\|?*\u0000-\u001f]/.test(trimmed)) return null;
  const hasExt = trimmed.toLowerCase().endsWith('.epub');
  const stem = hasExt ? trimmed.slice(0, -5).trim() : trimmed;
  if (!stem || /^\.+$/.test(stem)) return null;
  const ext = hasExt ? trimmed.slice(-5) : '.epub';
  return `${stem}${ext}`;
}

/**
 * Determines whether a drag/drop event should activate the EPUB drop target
 * (UX2-02), ignoring text/element drags and blocking drops during saves or
 * while any modal dialog is open.
 */
export function shouldAcceptDrop(
  types: ArrayLike<string> | null | undefined,
  saving: boolean,
  modalOpen: boolean,
): boolean {
  if (saving || modalOpen || !types) return false;
  for (let i = 0; i < types.length; i += 1) {
    if (types[i] === 'Files') return true;
  }
  return false;
}

/**
 * Selects singular vs plural reference count template (UX-14).
 */
export function formatRefCount(count: number, singular: string, plural: string): string {
  return (count === 1 ? singular : plural).replaceAll('{count}', String(count));
}
