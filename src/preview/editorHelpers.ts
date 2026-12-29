import { MARC_RELATORS, type EpubBook, type MetaEntry, type OpfDocument } from './epubEngine';
import type { Translations } from './i18n';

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


/** Human-readable (English) name for a MARC relator code (`aut` -> "Author"). */
export function marcRoleName(code: string): string | null {
  const normalized = code.trim().toLowerCase();
  return MARC_RELATORS.find(([c]) => c === normalized)?.[1] ?? null;
}

/** Common language codes (ISO 639-1 and 639-2) with English names. */
export const LANGUAGE_NAMES: ReadonlyArray<[string, string]> = [
  ['en', 'English'],
  ['pl', 'Polish'],
  ['de', 'German'],
  ['fr', 'French'],
  ['es', 'Spanish'],
  ['it', 'Italian'],
  ['pt', 'Portuguese'],
  ['nl', 'Dutch'],
  ['ru', 'Russian'],
  ['uk', 'Ukrainian'],
  ['cs', 'Czech'],
  ['sk', 'Slovak'],
  ['hr', 'Croatian'],
  ['sr', 'Serbian'],
  ['sl', 'Slovenian'],
  ['bg', 'Bulgarian'],
  ['mk', 'Macedonian'],
  ['be', 'Belarusian'],
  ['el', 'Greek'],
  ['tr', 'Turkish'],
  ['sv', 'Swedish'],
  ['da', 'Danish'],
  ['nb', 'Norwegian'],
  ['no', 'Norwegian'],
  ['fi', 'Finnish'],
  ['is', 'Icelandic'],
  ['et', 'Estonian'],
  ['lv', 'Latvian'],
  ['lt', 'Lithuanian'],
  ['hu', 'Hungarian'],
  ['ro', 'Romanian'],
  ['ca', 'Catalan'],
  ['eu', 'Basque'],
  ['gl', 'Galician'],
  ['cy', 'Welsh'],
  ['ga', 'Irish'],
  ['mt', 'Maltese'],
  ['sq', 'Albanian'],
  ['vi', 'Vietnamese'],
  ['id', 'Indonesian'],
  ['ms', 'Malay'],
  ['fil', 'Filipino'],
  ['tl', 'Filipino'],
  ['sw', 'Swahili'],
  ['hy', 'Armenian'],
  ['ka', 'Georgian'],
  ['ja', 'Japanese'],
  ['ko', 'Korean'],
  ['zh', 'Chinese'],
  ['ar', 'Arabic'],
  ['he', 'Hebrew'],
  ['fa', 'Persian'],
  ['hi', 'Hindi'],
  ['bn', 'Bengali'],
  ['ta', 'Tamil'],
  ['te', 'Telugu'],
  ['th', 'Thai'],
  ['la', 'Latin'],
  ['eng', 'English'],
  ['pol', 'Polish'],
  ['deu', 'German'],
  ['ger', 'German'],
  ['fra', 'French'],
  ['fre', 'French'],
  ['spa', 'Spanish'],
  ['ita', 'Italian'],
  ['por', 'Portuguese'],
  ['nld', 'Dutch'],
  ['dut', 'Dutch'],
  ['rus', 'Russian'],
  ['ukr', 'Ukrainian'],
  ['ces', 'Czech'],
  ['cze', 'Czech'],
  ['slk', 'Slovak'],
  ['hrv', 'Croatian'],
  ['srp', 'Serbian'],
  ['slv', 'Slovenian'],
  ['bul', 'Bulgarian'],
  ['mkd', 'Macedonian'],
  ['bel', 'Belarusian'],
  ['ell', 'Greek'],
  ['gre', 'Greek'],
  ['tur', 'Turkish'],
  ['swe', 'Swedish'],
  ['dan', 'Danish'],
  ['nor', 'Norwegian'],
  ['nob', 'Norwegian'],
  ['fin', 'Finnish'],
  ['isl', 'Icelandic'],
  ['est', 'Estonian'],
  ['lav', 'Latvian'],
  ['lit', 'Lithuanian'],
  ['hun', 'Hungarian'],
  ['ron', 'Romanian'],
  ['rum', 'Romanian'],
  ['cat', 'Catalan'],
  ['eus', 'Basque'],
  ['baq', 'Basque'],
  ['glg', 'Galician'],
  ['cym', 'Welsh'],
  ['wel', 'Welsh'],
  ['gle', 'Irish'],
  ['mlt', 'Maltese'],
  ['sqi', 'Albanian'],
  ['alb', 'Albanian'],
  ['vie', 'Vietnamese'],
  ['ind', 'Indonesian'],
  ['msa', 'Malay'],
  ['may', 'Malay'],
  ['swa', 'Swahili'],
  ['hye', 'Armenian'],
  ['arm', 'Armenian'],
  ['kat', 'Georgian'],
  ['geo', 'Georgian'],
  ['jpn', 'Japanese'],
  ['kor', 'Korean'],
  ['zho', 'Chinese'],
  ['chi', 'Chinese'],
  ['ara', 'Arabic'],
  ['heb', 'Hebrew'],
  ['fas', 'Persian'],
  ['per', 'Persian'],
  ['hin', 'Hindi'],
  ['ben', 'Bengali'],
  ['tam', 'Tamil'],
  ['tel', 'Telugu'],
  ['tha', 'Thai'],
  ['lat', 'Latin'],
];

/** English name for a language tag (`pl`, `pl-PL`, `pol` -> "Polish"). */
export function languageName(code: string): string | null {
  const primary = code.trim().split(/[-_]/)[0]?.toLowerCase() ?? '';
  return LANGUAGE_NAMES.find(([c]) => c === primary)?.[1] ?? null;
}

/** Raw tag label for tooltips, e.g. `dc:title` or `meta[calibre:title_sort]`. */
export function metadataEntryRawLabel(entry: MetaEntry): string {
  const attr = entry.attrs.name ?? entry.attrs.property;
  return attr ? `${entry.name}[${attr}]` : entry.name;
}

/**
 * Sigil-style human-readable, localized label for a metadata element,
 * mirroring `metadata_entry_label` in src/types.rs. `dc:identifier`
 * intentionally keeps its raw name, as in Sigil.
 */
export function metadataEntryLabel(entry: MetaEntry, tr: Translations): string {
  const meta = tr.meta_item_names;
  const prop = tr.prop_item_names;
  const tag = tr.tag_label_names;
  if (entry.kind === 'dc') {
    switch (entry.name) {
      case 'dc:title': return meta[25];
      case 'dc:creator': return meta[3];
      case 'dc:contributor': return meta[1];
      case 'dc:coverage': return meta[2];
      case 'dc:date': return meta[5];
      case 'dc:description': return meta[9];
      case 'dc:format': return meta[10];
      case 'dc:language': return meta[17];
      case 'dc:publisher': return meta[18];
      case 'dc:relation': return meta[19];
      case 'dc:rights': return meta[20];
      case 'dc:source': return meta[23];
      case 'dc:subject': return meta[24];
      case 'dc:type': return meta[27];
      default: return entry.name;
    }
  }
  if (entry.kind === 'meta') {
    const name = entry.attrs.name;
    if (name) {
      switch (name) {
        case 'calibre:title_sort': return meta[26];
        case 'calibre:series': return meta[21];
        case 'calibre:series_index': return meta[22];
        case 'calibre:author_sort': return tag[2];
        case 'calibre:rating': return tag[3];
        case 'cover': return tag[1];
        case 'dcterms:modified': return tag[4];
        default: return name;
      }
    }
    const property = entry.attrs.property;
    if (property) {
      switch (property) {
        case 'role': return prop[5];
        case 'file-as': return prop[3];
        case 'title-type': return tag[5];
        case 'display-seq': return tag[6];
        case 'belongs-to-collection': return tag[7];
        case 'group-position': return tag[8];
        case 'alternate-script': return tag[9];
        case 'dcterms:modified': return tag[4];
        case 'calibre:title_sort': return meta[26];
        case 'calibre:series': return meta[21];
        case 'calibre:series_index': return meta[22];
        default: return property;
      }
    }
    return entry.name;
  }
  if (entry.kind === 'link') return tag[10];
  return entry.name;
}

/**
 * Sigil-style label for an attribute sub-row. A standard identifier scheme
 * (ISBN, DOI, ...) is "Scheme"; anything else is "Custom Scheme".
 */
export function metadataAttrLabel(attr: string, value: string, tr: Translations): string {
  const prop = tr.prop_item_names;
  switch (attr) {
    case 'id': return prop[4];
    case 'opf:file-as':
    case 'file-as': return prop[3];
    case 'opf:role':
    case 'role': return prop[5];
    case 'opf:scheme':
    case 'scheme': {
      const standard = ['isbn', 'issn', 'doi', 'asin', 'uuid', 'urn', 'url', 'uri', 'pmid'];
      return standard.includes(value.trim().toLowerCase()) ? prop[6] : prop[1];
    }
    case 'opf:event':
    case 'event': return prop[2];
    case 'xml:lang': return prop[7];
    case 'lang': return tr.meta_item_names[17];
    case 'refines': return tr.tag_label_names[0];
    default: return attr;
  }
}

/**
 * Human-readable annotation shown next to an element's raw editable value
 * (`pl` -> "Polish", a `role` refinement `aut` -> "Author"). The stored
 * value is never rewritten.
 */
export function metadataValueHint(entry: MetaEntry, value: string): string | null {
  if (entry.kind === 'dc' && entry.name === 'dc:language') return languageName(value);
  if (entry.kind === 'meta' && entry.attrs.property === 'role') return marcRoleName(value);
  return null;
}

/** Human-readable annotation for an attribute sub-row value. */
export function metadataAttrValueHint(attr: string, value: string): string | null {
  if (attr === 'opf:role' || attr === 'role') return marcRoleName(value);
  if (attr === 'xml:lang' || attr === 'lang') return languageName(value);
  return null;
}
