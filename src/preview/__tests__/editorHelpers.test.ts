import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  type UndoState,
  applyCoalescedMutation,
  formatRefCount,
  languageName,
  marcRoleName,
  metadataAttrLabel,
  metadataAttrValueHint,
  metadataEntryLabel,
  metadataEntryRawLabel,
  metadataValueHint,
  normalizeSaveAsFilename,
  resolveEditorShortcut,
  setSubtitleInOpf,
  shouldAcceptDrop,
  syncSubjectsInOpf,
} from '../editorHelpers';
import type { EpubBook, OpfDocument } from '../epubEngine';
import { type LangCode, getPreviewUiText, getTranslations } from '../i18n';
import {
  getActiveModalDepth,
  isTopModalToken,
  pushModalToken,
  removeModalToken,
} from '../modalA11y';

function makeOpf(overrides: Partial<OpfDocument> = {}): OpfDocument {
  return {
    version: '3.0',
    packageAttrs: { 'unique-identifier': 'bookid' },
    metadataAttrs: {},
    metadata: [
      { uid: 1, kind: 'dc', name: 'dc:title', value: 'Main Title', attrs: { id: 'title-main' } },
      { uid: 2, kind: 'dc', name: 'dc:language', value: 'en', attrs: {} },
      { uid: 3, kind: 'dc', name: 'dc:identifier', value: 'urn:uuid:1234', attrs: { id: 'bookid' } },
    ],
    manifest: [],
    spineRaw: '<spine/>',
    guideRaw: null,
    nextUid: 10,
    ...overrides,
  };
}

function makeBook(title = 'Main Title', dirty = false): EpubBook {
  const opf = makeOpf({
    metadata: [
      { uid: 1, kind: 'dc', name: 'dc:title', value: title, attrs: { id: 'title-main' } },
      { uid: 2, kind: 'dc', name: 'dc:language', value: 'en', attrs: {} },
      { uid: 3, kind: 'dc', name: 'dc:identifier', value: 'urn:uuid:1234', attrs: { id: 'bookid' } },
    ],
  });
  return {
    fileName: 'sample.epub',
    originalSizeBytes: 0,
    opfPath: 'OEBPS/content.opf',
    opf,
    entries: new Map(),
    dirty,
  };
}

describe('resolveEditorShortcut (UX-02, UX-03)', () => {
  const base = {
    metaKey: false,
    ctrlKey: true,
    shiftKey: false,
    targetTagName: 'DIV',
    isContentEditable: false,
    hasBook: true,
    hasUndo: true,
    saving: false,
    modalOpen: false,
  };

  it('resolves standard open/save/save-as/undo chords', () => {
    assert.equal(resolveEditorShortcut({ ...base, key: 'o' }), 'open');
    assert.equal(resolveEditorShortcut({ ...base, key: 'O' }), 'open');
    assert.equal(resolveEditorShortcut({ ...base, key: 's' }), 'save');
    assert.equal(resolveEditorShortcut({ ...base, key: 's', shiftKey: true }), 'save-as');
    assert.equal(resolveEditorShortcut({ ...base, key: 'z' }), 'undo');
    assert.equal(resolveEditorShortcut({ ...base, ctrlKey: false, metaKey: true, key: 'z' }), 'undo');
  });

  it('returns null without modifier or on unsupported chords', () => {
    assert.equal(resolveEditorShortcut({ ...base, ctrlKey: false, metaKey: false, key: 's' }), null);
    assert.equal(resolveEditorShortcut({ ...base, key: 'o', shiftKey: true }), null);
    assert.equal(resolveEditorShortcut({ ...base, key: 'z', shiftKey: true }), null);
    assert.equal(resolveEditorShortcut({ ...base, key: 'k' }), null);
  });

  it('blocks all shortcuts while saving or when a modal is open', () => {
    for (const key of ['o', 's', 'z']) {
      assert.equal(resolveEditorShortcut({ ...base, key, saving: true }), null);
      assert.equal(resolveEditorShortcut({ ...base, key, modalOpen: true }), null);
    }
    assert.equal(resolveEditorShortcut({ ...base, key: 's', shiftKey: true, saving: true }), null);
    assert.equal(resolveEditorShortcut({ ...base, key: 's', shiftKey: true, modalOpen: true }), null);
  });

  it('requires book for save/save-as and undo stack for undo', () => {
    assert.equal(resolveEditorShortcut({ ...base, key: 's', hasBook: false }), null);
    assert.equal(resolveEditorShortcut({ ...base, key: 's', shiftKey: true, hasBook: false }), null);
    assert.equal(resolveEditorShortcut({ ...base, key: 'o', hasBook: false }), 'open');
    assert.equal(resolveEditorShortcut({ ...base, key: 'z', hasUndo: false }), null);
  });

  it('does not steal undo from editable controls', () => {
    for (const targetTagName of ['INPUT', 'TEXTAREA', 'SELECT', 'input']) {
      assert.equal(resolveEditorShortcut({ ...base, key: 'z', targetTagName }), null);
    }
    assert.equal(resolveEditorShortcut({ ...base, key: 'z', isContentEditable: true }), null);
    // Non-undo shortcuts remain available inside inputs when no modal is open.
    assert.equal(resolveEditorShortcut({ ...base, key: 's', targetTagName: 'INPUT' }), 'save');
  });
});

describe('applyCoalescedMutation (UX-05)', () => {
  it('coalesces consecutive edits sharing the same non-null coalesceKey', () => {
    const initial: UndoState = { book: makeBook('A'), history: [] };
    const r1 = applyCoalescedMutation(initial, (b) => makeBook(`${b.opf.metadata[0].value}B`), 20, null, 'title');
    assert.equal(r1.state.history.length, 1);
    assert.equal(r1.state.book?.dirty, true);
    assert.equal(r1.coalesceKey, 'title');

    const r2 = applyCoalescedMutation(r1.state, (b) => makeBook(`${b.opf.metadata[0].value}C`), 20, r1.coalesceKey, 'title');
    assert.equal(r2.state.history.length, 1);
    assert.equal(r2.state.history[0].opf.metadata[0].value, 'A');
    assert.equal(r2.state.book?.opf.metadata[0].value, 'ABC');
  });

  it('pushes a new snapshot when coalesceKey changes or is null', () => {
    const initial: UndoState = { book: makeBook('A'), history: [] };
    const r1 = applyCoalescedMutation(initial, () => makeBook('B'), 20, null, 'title');
    const r2 = applyCoalescedMutation(r1.state, () => makeBook('C'), 20, r1.coalesceKey, 'author');
    const r3 = applyCoalescedMutation(r2.state, () => makeBook('D'), 20, r2.coalesceKey, null);
    const r4 = applyCoalescedMutation(r3.state, () => makeBook('E'), 20, r3.coalesceKey, null);

    assert.equal(r4.state.history.length, 4);
    assert.deepEqual(
      r4.state.history.map((b) => b.opf.metadata[0].value),
      ['A', 'B', 'C', 'D'],
    );
  });

  it('caps history length at maxSteps', () => {
    let cur: UndoState = { book: makeBook('0'), history: [] };
    for (let i = 1; i <= 5; i += 1) {
      cur = applyCoalescedMutation(cur, () => makeBook(String(i)), 3, null, null).state;
    }
    assert.equal(cur.history.length, 3);
    assert.deepEqual(
      cur.history.map((b) => b.opf.metadata[0].value),
      ['2', '3', '4'],
    );
  });

  it('is a no-op when book is null', () => {
    const empty: UndoState = { book: null, history: [] };
    const res = applyCoalescedMutation(empty, (b) => b, 10, 'title', 'title');
    assert.equal(res.state, empty);
    assert.equal(res.coalesceKey, 'title');
  });
});

describe('setSubtitleInOpf (UX-20)', () => {
  it('creates subtitle and title-type refinement, updates it, and removes both when cleared', () => {
    const base = makeOpf();
    const added = setSubtitleInOpf(base, 'Part One');
    const titles = added.metadata.filter((m) => m.kind === 'dc' && m.name === 'dc:title');
    const refinements = added.metadata.filter(
      (m) => m.kind === 'meta' && m.attrs.property === 'title-type' && m.attrs.refines === '#title-sub',
    );
    assert.equal(titles.length, 2);
    assert.equal(titles[0].value, 'Main Title');
    assert.equal(titles[1].value, 'Part One');
    assert.equal(refinements.length, 1);
    assert.equal(refinements[0].value, 'subtitle');
    assert.equal(added.nextUid, base.nextUid + 2);

    const updated = setSubtitleInOpf(added, 'Part Two');
    assert.equal(updated.nextUid, added.nextUid);
    assert.equal(
      updated.metadata.find((m) => m.kind === 'dc' && m.attrs.id === 'title-sub')?.value,
      'Part Two',
    );

    const cleared = setSubtitleInOpf(updated, '   ');
    assert.equal(
      cleared.metadata.filter((m) => m.kind === 'dc' && m.name === 'dc:title').length,
      1,
    );
    assert.equal(
      cleared.metadata.filter((m) => m.kind === 'meta' && m.attrs.property === 'title-type').length,
      0,
    );
  });

  it('returns the original OPF reference when clearing a missing subtitle', () => {
    const base = makeOpf();
    assert.equal(setSubtitleInOpf(base, ''), base);
    assert.equal(setSubtitleInOpf(base, '   '), base);
  });
});

describe('syncSubjectsInOpf (UX-20)', () => {
  it('reuses existing UIDs for unchanged tags and allocates only for new tags', () => {
    const initial = syncSubjectsInOpf(makeOpf(), 'History, Fiction, Science');
    const initialMap = new Map(
      initial.metadata
        .filter((m) => m.kind === 'dc' && m.name === 'dc:subject')
        .map((m) => [m.value, m.uid]),
    );
    assert.equal(initialMap.size, 3);
    assert.equal(initial.nextUid, 13);

    // Identical list returns exact same object reference without advancing nextUid.
    const unchanged = syncSubjectsInOpf(initial, ' History , Fiction , Science ');
    assert.equal(unchanged, initial);
    assert.equal(unchanged.nextUid, 13);

    // Reorder + remove 'Fiction' + add 'Memoir'
    const updated = syncSubjectsInOpf(initial, 'Science, History, Memoir');
    const subjects = updated.metadata.filter((m) => m.kind === 'dc' && m.name === 'dc:subject');
    assert.deepEqual(
      subjects.map((s) => s.value),
      ['Science', 'History', 'Memoir'],
    );
    assert.equal(subjects[0].uid, initialMap.get('Science'));
    assert.equal(subjects[1].uid, initialMap.get('History'));
    assert.equal(subjects[2].uid, 13);
    assert.equal(updated.nextUid, 14);
  });

  it('removes all subjects when given empty or comma-only input', () => {
    const withSubjects = syncSubjectsInOpf(makeOpf(), 'Art, Design');
    const cleared = syncSubjectsInOpf(withSubjects, ' , , ');
    assert.equal(
      cleared.metadata.filter((m) => m.kind === 'dc' && m.name === 'dc:subject').length,
      0,
    );
  });
});

describe('normalizeSaveAsFilename (UX-25, UX2-04)', () => {
  it('trims and appends .epub when missing', () => {
    assert.equal(normalizeSaveAsFilename('my-book'), 'my-book.epub');
    assert.equal(normalizeSaveAsFilename('  novel.epub  '), 'novel.epub');
    assert.equal(normalizeSaveAsFilename(' my-book .epub'), 'my-book.epub');
    assert.equal(normalizeSaveAsFilename('Archive.EPUB'), 'Archive.EPUB');
  });

  it('rejects empty names, dot-only stems, path separators, invalid chars, and control chars', () => {
    assert.equal(normalizeSaveAsFilename(''), null);
    assert.equal(normalizeSaveAsFilename('   '), null);
    assert.equal(normalizeSaveAsFilename('.epub'), null);
    assert.equal(normalizeSaveAsFilename('..epub'), null);
    assert.equal(normalizeSaveAsFilename(' .epub'), null);
    assert.equal(normalizeSaveAsFilename('...epub'), null);
    assert.equal(normalizeSaveAsFilename('../escape.epub'), null);
    assert.equal(normalizeSaveAsFilename('dir/book.epub'), null);
    assert.equal(normalizeSaveAsFilename('dir\\book.epub'), null);
    assert.equal(normalizeSaveAsFilename('a:b.epub'), null);
    assert.equal(normalizeSaveAsFilename('a*b'), null);
    assert.equal(normalizeSaveAsFilename('a?b'), null);
    assert.equal(normalizeSaveAsFilename('a<b'), null);
    assert.equal(normalizeSaveAsFilename('a>b'), null);
    assert.equal(normalizeSaveAsFilename('a|b'), null);
    assert.equal(normalizeSaveAsFilename('a"b'), null);
    assert.equal(normalizeSaveAsFilename('\x00.epub'), null);
    assert.equal(normalizeSaveAsFilename('my\nbook.epub'), null);
  });
});

describe('shouldAcceptDrop (UX2-02)', () => {
  it('accepts file drags only when not saving and no modal is open', () => {
    assert.equal(shouldAcceptDrop(['Files'], false, false), true);
    assert.equal(shouldAcceptDrop(['text/plain', 'Files'], false, false), true);
    assert.equal(shouldAcceptDrop(['Files'], true, false), false);
    assert.equal(shouldAcceptDrop(['Files'], false, true), false);
    assert.equal(shouldAcceptDrop(['Files'], true, true), false);
  });

  it('rejects non-file drags and missing type lists', () => {
    assert.equal(shouldAcceptDrop(['text/plain'], false, false), false);
    assert.equal(shouldAcceptDrop([], false, false), false);
    assert.equal(shouldAcceptDrop(null, false, false), false);
    assert.equal(shouldAcceptDrop(undefined, false, false), false);
  });
});

describe('formatRefCount (UX-14)', () => {
  it('selects singular for 1 and plural otherwise', () => {
    assert.equal(formatRefCount(1, '{count} ref', '{count} refs'), '1 ref');
    assert.equal(formatRefCount(0, '{count} ref', '{count} refs'), '0 refs');
    assert.equal(formatRefCount(2, '{count} ref', '{count} refs'), '2 refs');
    assert.equal(formatRefCount(12, '{count} ref', '{count} refs'), '12 refs');
  });
});

describe('modalA11y stack helpers (UX-17)', () => {
  it('tracks LIFO modal order, ignores duplicate push, and handles middle removal', () => {
    const baseDepth = getActiveModalDepth();
    const first = Symbol('first');
    const second = Symbol('second');
    const third = Symbol('third');

    pushModalToken(first);
    pushModalToken(first);
    assert.equal(getActiveModalDepth(), baseDepth + 1);
    assert.equal(isTopModalToken(first), true);

    pushModalToken(second);
    pushModalToken(third);
    assert.equal(getActiveModalDepth(), baseDepth + 3);
    assert.equal(isTopModalToken(first), false);
    assert.equal(isTopModalToken(second), false);
    assert.equal(isTopModalToken(third), true);

    // Removing a non-top modal leaves the top unchanged.
    removeModalToken(second);
    assert.equal(getActiveModalDepth(), baseDepth + 2);
    assert.equal(isTopModalToken(third), true);

    // Removing top restores previous top.
    removeModalToken(third);
    assert.equal(isTopModalToken(first), true);

    removeModalToken(first);
    assert.equal(getActiveModalDepth(), baseDepth);
    assert.equal(isTopModalToken(first), false);
  });
});

describe('getPreviewUiText localized overrides (UX-14)', () => {
  it('preserves required placeholders across overridden locales', () => {
    const locales: LangCode[] = ['en', 'es', 'fr', 'de', 'pl'];
    for (const code of locales) {
      const ui = getPreviewUiText(code);
      assert.ok(ui.sourceArchiveFailed.includes('{err}'), `${code} sourceArchiveFailed missing {err}`);
      assert.ok(ui.imageScanFailed.includes('{err}'), `${code} imageScanFailed missing {err}`);
      assert.ok(ui.sourceLoadFailed.includes('{err}'), `${code} sourceLoadFailed missing {err}`);
      assert.ok(ui.refSingular.includes('{count}'), `${code} refSingular missing {count}`);
      assert.ok(ui.refPlural.includes('{count}'), `${code} refPlural missing {count}`);
      assert.ok(ui.setCoverFor.includes('{name}'), `${code} setCoverFor missing {name}`);
      assert.ok(ui.savingCancelled.length > 0, `${code} savingCancelled empty`);
      assert.ok(ui.saveAsEmptyError.length > 0, `${code} saveAsEmptyError empty`);
      assert.ok(ui.primaryNavAria.length > 0, `${code} primaryNavAria empty`);
      assert.ok(ui.loveAria.length > 0, `${code} loveAria empty`);
      assert.ok(ui.undoShortcutTitle.length > 0, `${code} undoShortcutTitle empty`);
      assert.ok(ui.clearFilter.length > 0, `${code} clearFilter empty`);
      assert.ok(ui.requiredField.length > 0, `${code} requiredField empty`);
      assert.ok(ui.cancelling.length > 0, `${code} cancelling empty`);
      assert.ok(ui.defaultsReset.length > 0, `${code} defaultsReset empty`);
      assert.ok(ui.loadingEditor.length > 0, `${code} loadingEditor empty`);
      assert.ok(ui.opensInNewTab.length > 0, `${code} opensInNewTab empty`);
    }
  });

  it('provides localized Polish values for all PreviewUiText keys', () => {
    const en = getPreviewUiText('en');
    const pl = getPreviewUiText('pl');
    for (const [key, value] of Object.entries(en)) {
      if (key === 'groups') {
        const enGroups = value as Record<string, string>;
        const plGroups = pl.groups as Record<string, string>;
        for (const groupKey of Object.keys(enGroups)) {
          assert.ok(
            typeof plGroups[groupKey] === 'string' && plGroups[groupKey].length > 0,
            `pl.groups.${groupKey} missing or empty`,
          );
          assert.notEqual(
            plGroups[groupKey],
            enGroups[groupKey],
            `pl.groups.${groupKey} fell back to English`,
          );
        }
      } else {
        const plValue = (pl as unknown as Record<string, string>)[key];
        assert.ok(
          typeof plValue === 'string' && plValue.length > 0,
          `pl.${key} missing or empty`,
        );
        assert.notEqual(plValue, value, `pl.${key} fell back to English`);
      }
    }
  });
});

describe('metadata tags Sigil labels and hints', () => {
  const tr = getTranslations('en');
  const dc = (name: string, value = '') => ({ uid: 1, kind: 'dc' as const, name, value, attrs: {} });
  const meta2 = (name: string) => ({
    uid: 2, kind: 'meta' as const, name: 'meta', value: '', attrs: { name, content: 'v' },
  });

  it('maps dc elements to human-readable labels, keeping dc:identifier raw', () => {
    assert.equal(metadataEntryLabel(dc('dc:title'), tr), 'Title');
    assert.equal(metadataEntryLabel(dc('dc:creator'), tr), 'Creator');
    assert.equal(metadataEntryLabel(dc('dc:publisher'), tr), 'Publisher');
    assert.equal(metadataEntryLabel(dc('dc:language', 'pl'), tr), 'Language');
    assert.equal(metadataEntryLabel(dc('dc:relation'), tr), 'Relation');
    assert.equal(metadataEntryLabel(dc('dc:rights'), tr), 'Rights');
    assert.equal(metadataEntryLabel(dc('dc:date'), tr), 'Date');
    assert.equal(metadataEntryLabel(dc('dc:identifier', 'urn:uuid:x'), tr), 'dc:identifier');
    assert.equal(metadataEntryRawLabel(dc('dc:title')), 'dc:title');
  });

  it('maps meta names Sigil-style with raw tooltip labels', () => {
    assert.equal(metadataEntryLabel(meta2('generator'), tr), 'generator');
    assert.equal(metadataEntryLabel(meta2('distributor'), tr), 'distributor');
    assert.equal(metadataEntryLabel(meta2('calibre:title_sort'), tr), 'Title for Sorting');
    assert.equal(metadataEntryRawLabel(meta2('calibre:title_sort')), 'meta[calibre:title_sort]');
    assert.equal(metadataEntryLabel(meta2('calibre:series'), tr), 'Series');
    assert.equal(metadataEntryLabel(meta2('calibre:series_index'), tr), 'Series Index');
  });

  it('labels property refinements and attribute sub-rows', () => {
    const role = {
      uid: 3, kind: 'meta' as const, name: 'meta', value: 'aut',
      attrs: { property: 'role', refines: '#creator-1' },
    };
    assert.equal(metadataEntryLabel(role, tr), 'Role');
    assert.equal(metadataValueHint(role, 'aut'), 'Author');
    assert.equal(metadataAttrLabel('opf:file-as', 'Doe, Jane', tr), 'File As');
    assert.equal(metadataAttrLabel('opf:role', 'aut', tr), 'Role');
    assert.equal(metadataAttrLabel('id', 'uid', tr), 'Id Attribute');
    assert.equal(metadataAttrLabel('opf:scheme', 'ISBN', tr), 'Scheme');
    assert.equal(metadataAttrLabel('opf:scheme', 'calibre', tr), 'Custom Scheme');
    assert.equal(metadataAttrLabel('refines', '#creator-1', tr), 'Refines');
  });

  it('annotates raw language and role codes without rewriting them', () => {
    assert.equal(metadataValueHint(dc('dc:language', 'pl'), 'pl'), 'Polish');
    assert.equal(languageName('pl-PL'), 'Polish');
    assert.equal(languageName('pol'), 'Polish');
    assert.equal(languageName('xx'), null);
    assert.equal(marcRoleName('aut'), 'Author');
    assert.equal(marcRoleName('edt'), 'Editor');
    assert.equal(marcRoleName('ill'), 'Illustrator');
    assert.equal(marcRoleName('trl'), 'Translator');
    assert.equal(marcRoleName('zzz'), null);
    assert.equal(metadataAttrValueHint('opf:role', 'aut'), 'Author');
    assert.equal(metadataAttrValueHint('xml:lang', 'pl'), 'Polish');
  });

  it('localizes the tab name and tag labels', () => {
    const pl = getTranslations('pl');
    assert.equal(tr.tab_metadata_tags, 'Metadata tags');
    assert.notEqual(pl.tab_metadata_tags, tr.tab_metadata_tags);
    assert.equal(pl.tag_label_names.length, 11);
    assert.ok(pl.tag_label_names.every((v) => v.trim().length > 0));
  });
});
