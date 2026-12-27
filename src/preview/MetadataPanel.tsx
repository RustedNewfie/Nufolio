import {
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  Check,
  CheckCircle2,
  Code2,
  Copy,
  Plus,
  Trash2,
} from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import {
  setSubtitleInOpf,
  syncSubjectsInOpf,
} from './editorHelpers';
import {
  type EpubBook,
  MARC_RELATORS,
  type OpfDocument,
  type ValidationMessage,
  getFirstDc,
  getMetaProperty,
  getNestedFlattenWarnings,
  getSeriesInfo,
  setFirstDc,
  setMetaProperty,
  setSeriesInfo,
} from './epubEngine';
import {
  type PreviewUiText,
  type Translations,
  fillTemplate,
  getPreviewUiText,
} from './i18n';
import { type EInkTokens } from './themeTokens';

export type EditorTab = 'metadata' | 'tags' | 'xml';

interface MetadataPanelProps {
  book: EpubBook;
  activeTab: EditorTab;
  autoUpdateModified: boolean;
  opfXml: string;
  validationIssues: ValidationMessage[];
  tokens: EInkTokens;
  tr: Translations;
  ui?: PreviewUiText;
  onTabChange: (tab: EditorTab) => void;
  onMutateBook: (fn: (prev: EpubBook) => EpubBook, coalesceKey?: string | null) => void;
  onCoalesceReset?: () => void;
  onCloseBook: () => void;
}

function withCreatorRefinement(
  opf: OpfDocument,
  property: 'role' | 'file-as',
  value: string,
): OpfDocument {
  const creator = opf.metadata.find((m) => m.kind === 'dc' && m.name === 'dc:creator');
  if (!creator) return opf;
  if (opf.version === '2.0') {
    const attrKey = property === 'role' ? 'opf:role' : 'opf:file-as';
    return {
      ...opf,
      metadata: opf.metadata.map((m) => {
        if (m.uid !== creator.uid) return m;
        const attrs = { ...m.attrs };
        if (value.trim()) attrs[attrKey] = value;
        else delete attrs[attrKey];
        return { ...m, attrs };
      }),
    };
  }
  const id = creator.attrs.id || 'creator-1';
  const withId: OpfDocument = creator.attrs.id
    ? opf
    : {
        ...opf,
        metadata: opf.metadata.map((m) =>
          m.uid === creator.uid ? { ...m, attrs: { ...m.attrs, id } } : m,
        ),
      };
  return setMetaProperty(withId, property, value, `#${id}`);
}

export function MetadataPanel({
  book,
  activeTab,
  autoUpdateModified,
  opfXml,
  validationIssues,
  tokens,
  tr,
  ui = getPreviewUiText('en'),
  onTabChange,
  onMutateBook,
  onCoalesceReset,
  onCloseBook,
}: MetadataPanelProps) {
  const {
    isDark,
    dividerClass,
    subtleSurface,
    mutedClass,
    inputClass,
    secondaryBtn,
    primaryBtn,
    ghostBtn,
  } = tokens;
  const [copiedXml, setCopiedXml] = useState(false);
  const [copyError, setCopyError] = useState(false);

  const titleMainEntry = book.opf.metadata.find(
    (m) => m.kind === 'dc' && m.name === 'dc:title',
  );
  const titleSubEntry = book.opf.metadata.find(
    (m) => m.kind === 'dc' && m.name === 'dc:title' && m.uid !== titleMainEntry?.uid,
  );
  const creatorEntry = book.opf.metadata.find(
    (m) => m.kind === 'dc' && m.name === 'dc:creator',
  );
  const creatorRole = creatorEntry?.attrs.id
    ? book.opf.metadata.find(
        (m) =>
          m.kind === 'meta' &&
          m.attrs.property === 'role' &&
          m.attrs.refines === `#${creatorEntry.attrs.id}`,
      )?.value ??
      creatorEntry.attrs['opf:role'] ??
      'aut'
    : creatorEntry?.attrs['opf:role'] ?? 'aut';
  const creatorFileAs = creatorEntry?.attrs.id
    ? book.opf.metadata.find(
        (m) =>
          m.kind === 'meta' &&
          m.attrs.property === 'file-as' &&
          m.attrs.refines === `#${creatorEntry.attrs.id}`,
      )?.value ??
      creatorEntry.attrs['opf:file-as'] ??
      ''
    : creatorEntry?.attrs['opf:file-as'] ?? '';
  const series = getSeriesInfo(book.opf);
  const subjectsCsv = book.opf.metadata
    .filter((m) => m.kind === 'dc' && m.name === 'dc:subject')
    .map((m) => m.value)
    .join(', ');
  const [subjectsDraft, setSubjectsDraft] = useState(subjectsCsv);
  const subjectsFocusedRef = useRef(false);
  const copyTimerRef = useRef<number | null>(null);
  const focusNewUidRef = useRef<number | null>(null);
  const pendingMoveFocusRef = useRef<{ uid: number; preferred: 'up' | 'down' } | null>(null);
  const nestedWarnings = getNestedFlattenWarnings(book.opf);
  const modifiedStamp = getMetaProperty(book.opf, 'dcterms:modified');

  useEffect(() => {
    if (!subjectsFocusedRef.current) {
      setSubjectsDraft(subjectsCsv);
    }
  }, [subjectsCsv, book.opfPath, book.fileName]);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  useEffect(() => {
    const newUid = focusNewUidRef.current;
    if (newUid !== null) {
      focusNewUidRef.current = null;
      const input = document.querySelector<HTMLInputElement>(`[data-tag-uid="${newUid}"]`);
      if (input) {
        input.scrollIntoView({ block: 'nearest' });
        input.focus();
      }
    }
    const move = pendingMoveFocusRef.current;
    if (move !== null) {
      pendingMoveFocusRef.current = null;
      const fallbackDir = move.preferred === 'up' ? 'down' : 'up';
      const preferredBtn = document.querySelector<HTMLButtonElement>(
        `[data-tag-move-${move.preferred}="${move.uid}"]`,
      );
      const fallbackBtn = document.querySelector<HTMLButtonElement>(
        `[data-tag-move-${fallbackDir}="${move.uid}"]`,
      );
      const input = document.querySelector<HTMLInputElement>(`[data-tag-uid="${move.uid}"]`);
      if (preferredBtn && !preferredBtn.disabled) {
        preferredBtn.scrollIntoView({ block: 'nearest' });
        preferredBtn.focus();
      } else if (fallbackBtn && !fallbackBtn.disabled) {
        fallbackBtn.scrollIntoView({ block: 'nearest' });
        fallbackBtn.focus();
      } else if (input) {
        input.scrollIntoView({ block: 'nearest' });
        input.focus();
      }
    }
  }, [book.opf.metadata]);

  const moveTag = (index: number, delta: number) => {
    const target = index + delta;
    if (target < 0 || target >= book.opf.metadata.length) return;
    const item = book.opf.metadata[index];
    if (item) {
      pendingMoveFocusRef.current = { uid: item.uid, preferred: delta < 0 ? 'up' : 'down' };
    }
    onMutateBook((prev) => {
      const metadata = [...prev.opf.metadata];
      const [moved] = metadata.splice(index, 1);
      metadata.splice(target, 0, moved);
      return { ...prev, opf: { ...prev.opf, metadata } };
    });
  };

  const handleCopyXml = async () => {
    try {
      await navigator.clipboard.writeText(opfXml);
      setCopyError(false);
      setCopiedXml(true);
      if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
      copyTimerRef.current = window.setTimeout(() => {
        setCopiedXml(false);
        copyTimerRef.current = null;
      }, 1500);
    } catch {
      setCopiedXml(false);
      setCopyError(true);
      if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
      copyTimerRef.current = window.setTimeout(() => {
        setCopyError(false);
        copyTimerRef.current = null;
      }, 2000);
    }
  };

  const titleInvalid = !titleMainEntry?.value.trim();
  const langInvalid = !getFirstDc(book.opf, 'dc:language').trim();
  const idInvalid = !getFirstDc(book.opf, 'dc:identifier').trim();

  const tabIds: ReadonlyArray<EditorTab> = ['metadata', 'tags', 'xml'];
  const handleTabKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const idx = tabIds.indexOf(activeTab);
    if (idx < 0) return;
    let nextIdx = -1;
    if (e.key === 'ArrowRight') nextIdx = (idx + 1) % tabIds.length;
    else if (e.key === 'ArrowLeft') nextIdx = (idx - 1 + tabIds.length) % tabIds.length;
    else if (e.key === 'Home') nextIdx = 0;
    else if (e.key === 'End') nextIdx = tabIds.length - 1;
    if (nextIdx >= 0) {
      e.preventDefault();
      const next = tabIds[nextIdx];
      onCoalesceReset?.();
      onTabChange(next);
      document.getElementById(`nufolio-editor-tab-${next}`)?.focus();
    }
  };

  return (
    <div className="p-5 flex flex-col min-w-0">
      {/* Segmented Editor Navigation + Close Action */}
      <div className={`flex flex-wrap items-center justify-between gap-3 pb-3 border-b ${dividerClass}`}>
        <div
          role="tablist"
          aria-label={ui.opfEditorViews}
          onKeyDown={handleTabKeyDown}
          className={`inline-flex items-center p-1 border ${isDark ? 'border-white/30 bg-neutral-950' : 'border-black/25 bg-neutral-100'}`}
        >
          {(
            [
              ['metadata', tr.tab_metadata],
              ['tags', `${tr.tab_all_tags} (${book.opf.metadata.length})`],
              ['xml', tr.tab_opf_xml],
            ] as const
          ).map(([id, label]) => {
            const active = activeTab === id;
            return (
              <button
                key={id}
                id={`nufolio-editor-tab-${id}`}
                type="button"
                role="tab"
                tabIndex={active ? 0 : -1}
                aria-selected={active}
                aria-controls={`nufolio-editor-panel-${id}`}
                onClick={() => {
                  onCoalesceReset?.();
                  onTabChange(id);
                }}
                className={`px-3 py-1.5 min-h-[32px] text-xs font-bold rounded-none transition-colors cursor-pointer whitespace-nowrap ui-press ui-focus ${
                  active
                    ? isDark
                      ? 'bg-white text-black'
                      : 'bg-black text-white'
                    : isDark
                      ? 'text-neutral-300 hover:text-white'
                      : 'text-neutral-700 hover:text-black'
                }`}
              >
                {label}
              </button>
            );
          })}
        </div>

        <button
          type="button"
          onClick={onCloseBook}
          className={`px-2 py-1.5 text-xs font-bold underline-offset-4 hover:underline cursor-pointer ${ghostBtn}`}
        >
          {tr.btn_close_book}
        </button>
      </div>

      {/* Live Pre-Save EPUB Validation Bar */}
      <div
        role="status"
        aria-live="polite"
        aria-atomic="true"
        className={`py-2.5 border-b text-xs ${dividerClass}`}
      >
        {validationIssues.length === 0 && nestedWarnings.length === 0 ? (
          <div className="flex items-center gap-2 text-green-800 dark:text-green-300 font-bold">
            <CheckCircle2 className="w-4 h-4 shrink-0" aria-hidden="true" />
            <span>{tr.validation_ok}</span>
          </div>
        ) : (
          <div className="space-y-1.5">
            {validationIssues.length > 0 && (
              <div className="space-y-1 text-red-700 dark:text-red-400">
                <div className="flex items-center gap-2 font-bold">
                  <AlertTriangle className="w-4 h-4 shrink-0" aria-hidden="true" />
                  <span>
                    {tr.heading_validation} ({validationIssues.length})
                  </span>
                </div>
                <ul className="pl-6 list-disc space-y-0.5">
                  {validationIssues.map((issue, idx) => (
                    <li key={`${issue.field}-${idx}`}>{issue.message}</li>
                  ))}
                </ul>
              </div>
            )}
            {nestedWarnings.length > 0 && (
              <div className="space-y-1 text-amber-800 dark:text-amber-300">
                {nestedWarnings.map((name) => (
                  <p key={name} className="font-bold">
                    {fillTemplate(tr.warn_nested_flatten, { name })}
                  </p>
                ))}
              </div>
            )}
          </div>
        )}
      </div>

      {activeTab === 'metadata' && (
        <div
          key="tab-metadata"
          id="nufolio-editor-panel-metadata"
          role="tabpanel"
          aria-labelledby="nufolio-editor-tab-metadata"
          className="pt-4 space-y-5 overflow-y-auto max-h-[600px] pr-1 ui-panel-in"
        >
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
            <label className="block space-y-1.5">
              <span className="text-sm font-bold block">
                {tr.field_title}{' '}
                <span aria-hidden="true" className="text-red-700 dark:text-red-400">*</span>
                <span className="sr-only">({ui.requiredField})</span>
              </span>
              <input
                type="text"
                aria-required="true"
                aria-invalid={titleInvalid}
                aria-describedby={titleInvalid ? 'nufolio-err-title' : undefined}
                value={titleMainEntry?.value ?? ''}
                onBlur={() => onCoalesceReset?.()}
                onChange={(e) =>
                  onMutateBook(
                    (prev) => ({
                      ...prev,
                      opf: setFirstDc(prev.opf, 'dc:title', e.target.value),
                    }),
                    'dc:title',
                  )
                }
                className={`w-full px-3 py-2 min-h-[40px] text-sm border rounded-none ${inputClass} ${
                  titleInvalid ? 'border-red-700 dark:border-red-400' : ''
                }`}
              />
              {titleInvalid && (
                <span
                  id="nufolio-err-title"
                  className="block text-xs font-bold text-red-700 dark:text-red-400"
                >
                  {fillTemplate(tr.validation_empty_field, { field: tr.field_title })}
                </span>
              )}
            </label>

            <label className="block space-y-1.5">
              <span className="text-sm font-bold block">{ui.subtitle}</span>
              <input
                type="text"
                value={titleSubEntry?.value ?? ''}
                onBlur={() => onCoalesceReset?.()}
                onChange={(e) => {
                  const val = e.target.value;
                  onMutateBook(
                    (prev) => ({
                      ...prev,
                      opf: setSubtitleInOpf(prev.opf, val),
                    }),
                    'dc:title:subtitle',
                  );
                }}
                className={`w-full px-3 py-2 min-h-[40px] text-sm border rounded-none ${inputClass}`}
              />
            </label>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-[1fr_160px_1fr] gap-4">
            <label className="block space-y-1.5">
              <span className="text-sm font-bold block">{tr.field_author}</span>
              <input
                type="text"
                value={creatorEntry?.value ?? ''}
                onBlur={() => onCoalesceReset?.()}
                onChange={(e) =>
                  onMutateBook(
                    (prev) => ({
                      ...prev,
                      opf: setFirstDc(prev.opf, 'dc:creator', e.target.value),
                    }),
                    'dc:creator',
                  )
                }
                className={`w-full px-3 py-2 min-h-[40px] text-sm border rounded-none ${inputClass}`}
              />
            </label>

            <label className="block space-y-1.5">
              <span className="text-sm font-bold block">{ui.marcRole}</span>
              <select
                value={creatorRole}
                onChange={(e) =>
                  onMutateBook((prev) => ({
                    ...prev,
                    opf: withCreatorRefinement(prev.opf, 'role', e.target.value),
                  }))
                }
                className={`w-full px-2.5 py-2 min-h-[40px] text-sm border rounded-none ${inputClass}`}
              >
                {MARC_RELATORS.map(([code, label]) => (
                  <option key={code} value={code}>
                    {code} — {label}
                  </option>
                ))}
              </select>
            </label>

            <label className="block space-y-1.5">
              <span className="text-sm font-bold block">{ui.fileAs}</span>
              <input
                type="text"
                value={creatorFileAs}
                placeholder="Lindholm, Henrik"
                onBlur={() => onCoalesceReset?.()}
                onChange={(e) =>
                  onMutateBook(
                    (prev) => ({
                      ...prev,
                      opf: withCreatorRefinement(prev.opf, 'file-as', e.target.value),
                    }),
                    'creator:file-as',
                  )
                }
                className={`w-full px-3 py-2 min-h-[40px] text-sm border rounded-none ${inputClass}`}
              />
            </label>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
            <label className="block space-y-1.5">
              <span className="text-sm font-bold block">
                {tr.field_language}{' '}
                <span aria-hidden="true" className="text-red-700 dark:text-red-400">*</span>
                <span className="sr-only">({ui.requiredField})</span>
              </span>
              <input
                type="text"
                aria-required="true"
                aria-invalid={langInvalid}
                aria-describedby={langInvalid ? 'nufolio-err-language' : undefined}
                value={getFirstDc(book.opf, 'dc:language')}
                onBlur={() => onCoalesceReset?.()}
                onChange={(e) =>
                  onMutateBook(
                    (prev) => ({
                      ...prev,
                      opf: setFirstDc(prev.opf, 'dc:language', e.target.value),
                    }),
                    'dc:language',
                  )
                }
                className={`w-full px-3 py-2 min-h-[40px] text-sm font-mono border rounded-none ${inputClass} ${
                  langInvalid ? 'border-red-700 dark:border-red-400' : ''
                }`}
              />
              {langInvalid && (
                <span
                  id="nufolio-err-language"
                  className="block text-xs font-bold text-red-700 dark:text-red-400"
                >
                  {fillTemplate(tr.validation_empty_field, { field: tr.field_language })}
                </span>
              )}
            </label>

            <label className="block space-y-1.5">
              <span className="text-sm font-bold block">
                {tr.field_identifier}{' '}
                <span aria-hidden="true" className="text-red-700 dark:text-red-400">*</span>
                <span className="sr-only">({ui.requiredField})</span>
              </span>
              <input
                type="text"
                aria-required="true"
                aria-invalid={idInvalid}
                aria-describedby={idInvalid ? 'nufolio-err-identifier' : undefined}
                value={getFirstDc(book.opf, 'dc:identifier')}
                onBlur={() => onCoalesceReset?.()}
                onChange={(e) =>
                  onMutateBook(
                    (prev) => ({
                      ...prev,
                      opf: setFirstDc(prev.opf, 'dc:identifier', e.target.value),
                    }),
                    'dc:identifier',
                  )
                }
                className={`w-full px-3 py-2 min-h-[40px] text-sm font-mono border rounded-none ${inputClass} ${
                  idInvalid ? 'border-red-700 dark:border-red-400' : ''
                }`}
              />
              {idInvalid && (
                <span
                  id="nufolio-err-identifier"
                  className="block text-xs font-bold text-red-700 dark:text-red-400"
                >
                  {fillTemplate(tr.validation_empty_field, { field: tr.field_identifier })}
                </span>
              )}
            </label>

            <label className="block space-y-1.5">
              <span className="text-sm font-bold block">{tr.field_date}</span>
              <input
                type="text"
                value={getFirstDc(book.opf, 'dc:date')}
                placeholder="YYYY-MM-DD"
                onBlur={() => onCoalesceReset?.()}
                onChange={(e) =>
                  onMutateBook(
                    (prev) => ({
                      ...prev,
                      opf: setFirstDc(prev.opf, 'dc:date', e.target.value),
                    }),
                    'dc:date',
                  )
                }
                className={`w-full px-3 py-2 min-h-[40px] text-sm font-mono tabular-nums border rounded-none ${inputClass}`}
              />
            </label>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
            <label className="block space-y-1.5">
              <span className="text-sm font-bold block">{tr.field_publisher}</span>
              <input
                type="text"
                value={getFirstDc(book.opf, 'dc:publisher')}
                onBlur={() => onCoalesceReset?.()}
                onChange={(e) =>
                  onMutateBook(
                    (prev) => ({
                      ...prev,
                      opf: setFirstDc(prev.opf, 'dc:publisher', e.target.value),
                    }),
                    'dc:publisher',
                  )
                }
                className={`w-full px-3 py-2 min-h-[40px] text-sm border rounded-none ${inputClass}`}
              />
            </label>

            <label className="block space-y-1.5">
              <span className="text-sm font-bold block">{tr.field_rights}</span>
              <input
                type="text"
                value={getFirstDc(book.opf, 'dc:rights')}
                onBlur={() => onCoalesceReset?.()}
                onChange={(e) =>
                  onMutateBook(
                    (prev) => ({
                      ...prev,
                      opf: setFirstDc(prev.opf, 'dc:rights', e.target.value),
                    }),
                    'dc:rights',
                  )
                }
                className={`w-full px-3 py-2 min-h-[40px] text-sm border rounded-none ${inputClass}`}
              />
            </label>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-[1fr_120px] gap-4">
            <label className="block space-y-1.5">
              <span className="text-sm font-bold block">{ui.seriesCollection}</span>
              <input
                type="text"
                value={series.name}
                onBlur={() => onCoalesceReset?.()}
                onChange={(e) =>
                  onMutateBook(
                    (prev) => ({
                      ...prev,
                      opf: setSeriesInfo(prev.opf, e.target.value, series.position),
                    }),
                    'series:name',
                  )
                }
                className={`w-full px-3 py-2 min-h-[40px] text-sm border rounded-none ${inputClass}`}
              />
            </label>

            <label className="block space-y-1.5">
              <span className="text-sm font-bold block">{ui.position}</span>
              <input
                type="text"
                value={series.position}
                onBlur={() => onCoalesceReset?.()}
                onChange={(e) =>
                  onMutateBook(
                    (prev) => ({
                      ...prev,
                      opf: setSeriesInfo(prev.opf, series.name, e.target.value),
                    }),
                    'series:position',
                  )
                }
                className={`w-full px-3 py-2 min-h-[40px] text-sm font-mono tabular-nums border rounded-none ${inputClass}`}
              />
            </label>
          </div>

          <label className="block space-y-1.5">
            <span className="text-sm font-bold block">
              {tr.field_subject}{' '}
              <span className={`font-normal text-xs ${mutedClass}`}>{ui.commaSeparated}</span>
            </span>
            <input
              type="text"
              value={subjectsDraft}
              onFocus={() => {
                subjectsFocusedRef.current = true;
              }}
              onBlur={() => {
                subjectsFocusedRef.current = false;
                onCoalesceReset?.();
                setSubjectsDraft(subjectsCsv);
              }}
              onChange={(e) => {
                const raw = e.target.value;
                setSubjectsDraft(raw);
                onMutateBook(
                  (prev) => ({
                    ...prev,
                    opf: syncSubjectsInOpf(prev.opf, raw),
                  }),
                  'dc:subject',
                );
              }}
              className={`w-full px-3 py-2 min-h-[40px] text-sm border rounded-none ${inputClass}`}
            />
          </label>

          <label className="block space-y-1.5">
            <span className="text-sm font-bold block">{tr.field_description}</span>
            <textarea
              rows={3}
              value={getFirstDc(book.opf, 'dc:description')}
              onBlur={() => onCoalesceReset?.()}
              onChange={(e) =>
                onMutateBook(
                  (prev) => ({
                    ...prev,
                    opf: setFirstDc(prev.opf, 'dc:description', e.target.value),
                  }),
                  'dc:description',
                )
              }
              className={`w-full px-3 py-2 text-sm border rounded-none resize-y leading-relaxed ${inputClass}`}
            />
          </label>

          {book.opf.version === '3.0' && (
            <div
              className={`pt-3 border-t flex flex-wrap items-center justify-between gap-2 text-xs font-mono tabular-nums ${dividerClass} ${mutedClass}`}
            >
              <span>dcterms:modified: {modifiedStamp || ui.modifiedNotSet}</span>
              <span>
                {autoUpdateModified ? ui.autoUpdateOn : ui.autoUpdateOff}
              </span>
            </div>
          )}
        </div>
      )}

      {activeTab === 'tags' && (
        <div
          key="tab-tags"
          id="nufolio-editor-panel-tags"
          role="tabpanel"
          aria-labelledby="nufolio-editor-tab-tags"
          className="pt-4 flex flex-col min-h-0 flex-1 ui-panel-in"
        >
          <div className="flex flex-wrap items-center gap-2 mb-3">
            <button
              type="button"
              onClick={() => {
                focusNewUidRef.current = book.opf.nextUid;
                onMutateBook((prev) => ({
                  ...prev,
                  opf: {
                    ...prev.opf,
                    nextUid: prev.opf.nextUid + 1,
                    metadata: [
                      ...prev.opf.metadata,
                      {
                        uid: prev.opf.nextUid,
                        kind: 'dc',
                        name: 'dc:subject',
                        value: 'New Subject',
                        attrs: {},
                      },
                    ],
                  },
                }));
              }}
              className={`inline-flex items-center gap-1.5 px-3 py-1.5 min-h-[36px] text-xs font-bold border rounded-none cursor-pointer ${secondaryBtn}`}
            >
              <Plus className="w-3.5 h-3.5" aria-hidden="true" />
              <span>{tr.btn_add_dc_entry}</span>
            </button>
            <button
              type="button"
              onClick={() => {
                focusNewUidRef.current = book.opf.nextUid;
                onMutateBook((prev) => ({
                  ...prev,
                  opf: {
                    ...prev.opf,
                    nextUid: prev.opf.nextUid + 1,
                    metadata: [
                      ...prev.opf.metadata,
                      prev.opf.version === '3.0'
                        ? {
                            uid: prev.opf.nextUid,
                            kind: 'meta',
                            name: 'meta',
                            value: 'value',
                            attrs: { property: 'schema:accessibilitySummary' },
                          }
                        : {
                            uid: prev.opf.nextUid,
                            kind: 'meta',
                            name: 'meta',
                            value: '',
                            attrs: { name: 'custom:tag', content: 'value' },
                          },
                    ],
                  },
                }));
              }}
              className={`inline-flex items-center gap-1.5 px-3 py-1.5 min-h-[36px] text-xs font-bold border rounded-none cursor-pointer ${secondaryBtn}`}
            >
              <Plus className="w-3.5 h-3.5" aria-hidden="true" />
              <span>{ui.addMeta}</span>
            </button>
          </div>

          <div
            className={`overflow-y-auto max-h-[540px] divide-y ${
              isDark ? 'divide-white/15 border-white/25' : 'divide-black/15 border-black/25'
            } border`}
          >
            {book.opf.metadata.map((entry, idx) => {
              const isContentAttr = entry.kind === 'meta' && 'content' in entry.attrs;
              const attrSummary = Object.entries(entry.attrs)
                .filter(([k]) => k !== 'content')
                .map(([k, v]) => `${k}="${v}"`)
                .join(' ');
              const rowLabel = attrSummary ? `${entry.name} (${attrSummary})` : entry.name;
              return (
                <div
                  key={entry.uid}
                  className="p-2.5 flex flex-wrap sm:flex-nowrap items-center gap-2.5 text-xs"
                >
                  <div className="w-40 shrink-0">
                    <div className="font-mono font-bold truncate" title={entry.name}>
                      {entry.name}
                    </div>
                    {attrSummary && (
                      <div className={`font-mono text-xs truncate ${mutedClass}`} title={attrSummary}>
                        {attrSummary}
                      </div>
                    )}
                  </div>
                  <input
                    type="text"
                    data-tag-uid={entry.uid}
                    aria-label={rowLabel}
                    value={isContentAttr ? entry.attrs.content ?? '' : entry.value}
                    onBlur={() => onCoalesceReset?.()}
                    onChange={(e) => {
                      const val = e.target.value;
                      onMutateBook(
                        (prev) => ({
                          ...prev,
                          opf: {
                            ...prev.opf,
                            metadata: prev.opf.metadata.map((m) =>
                              m.uid === entry.uid
                                ? isContentAttr
                                  ? { ...m, attrs: { ...m.attrs, content: val } }
                                  : { ...m, value: val }
                                : m,
                            ),
                          },
                        }),
                        `tag:${entry.uid}`,
                      );
                    }}
                    className={`flex-1 min-w-[160px] px-2.5 py-1.5 min-h-[36px] text-xs font-mono border rounded-none ${inputClass}`}
                  />
                  <div className="flex items-center gap-1 shrink-0">
                    <button
                      type="button"
                      data-tag-move-up={entry.uid}
                      onClick={() => moveTag(idx, -1)}
                      disabled={idx === 0}
                      aria-label={`${ui.moveUp}: ${rowLabel}`}
                      className={`inline-flex items-center justify-center w-8 h-8 border rounded-none cursor-pointer ${secondaryBtn}`}
                    >
                      <ArrowUp className="w-3.5 h-3.5" aria-hidden="true" />
                    </button>
                    <button
                      type="button"
                      data-tag-move-down={entry.uid}
                      onClick={() => moveTag(idx, 1)}
                      disabled={idx === book.opf.metadata.length - 1}
                      aria-label={`${ui.moveDown}: ${rowLabel}`}
                      className={`inline-flex items-center justify-center w-8 h-8 border rounded-none cursor-pointer ${secondaryBtn}`}
                    >
                      <ArrowDown className="w-3.5 h-3.5" aria-hidden="true" />
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        onMutateBook((prev) => ({
                          ...prev,
                          opf: {
                            ...prev.opf,
                            metadata: prev.opf.metadata.filter((m) => m.uid !== entry.uid),
                          },
                        }))
                      }
                      aria-label={`${tr.btn_remove_entry}: ${rowLabel}`}
                      className={`inline-flex items-center justify-center w-8 h-8 border rounded-none cursor-pointer ${secondaryBtn}`}
                    >
                      <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}

      {activeTab === 'xml' && (
        <div
          key="tab-xml"
          id="nufolio-editor-panel-xml"
          role="tabpanel"
          aria-labelledby="nufolio-editor-tab-xml"
          className="pt-4 flex flex-col flex-1 min-h-0 ui-panel-in"
        >
          <div className="flex flex-wrap items-center justify-between gap-2 text-xs font-mono mb-2.5">
            <span className={`inline-flex items-center gap-1.5 min-w-0 ${mutedClass}`}>
              <Code2 className="w-4 h-4 shrink-0" aria-hidden="true" />
              <span className="truncate min-w-0" title={book.opfPath}>
                {book.opfPath}
              </span>
            </span>
            <button
              type="button"
              onClick={handleCopyXml}
              aria-live="polite"
              className={`inline-flex items-center gap-1.5 px-3 py-1.5 min-h-[34px] text-xs font-bold border rounded-none cursor-pointer shrink-0 ${secondaryBtn}`}
            >
              {copiedXml ? (
                <>
                  <Check className="w-3.5 h-3.5 ui-pop" aria-hidden="true" />
                  <span>{ui.copied}</span>
                </>
              ) : copyError ? (
                <span className="text-red-700 dark:text-red-400">{ui.copyFailed}</span>
              ) : (
                <>
                  <Copy className="w-3.5 h-3.5" aria-hidden="true" />
                  <span>{ui.copyOpfXml}</span>
                </>
              )}
            </button>
          </div>
          <pre
            tabIndex={0}
            role="region"
            aria-label={`${tr.tab_opf_xml}: ${book.opfPath}`}
            className={`p-4 border font-mono text-xs leading-relaxed overflow-auto max-h-[540px] flex-1 ui-focus ${
              isDark ? 'border-white/25' : 'border-black/20'
            } ${subtleSurface}`}
          >
            <code>{opfXml}</code>
          </pre>
        </div>
      )}
    </div>
  );
}
