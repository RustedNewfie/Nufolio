import { ArrowDown, ArrowUp, Code2, Plus, Trash2 } from 'lucide-react';
import {
  type EpubBook,
  MARC_RELATORS,
  type MetaEntry,
  type OpfDocument,
  getFirstDc,
  getMetaProperty,
  getSeriesInfo,
  setFirstDc,
  setMetaProperty,
  setSeriesInfo,
} from './epubEngine';
import { type Translations } from './i18n';
import { type EInkTokens } from './themeTokens';

export type EditorTab = 'metadata' | 'tags' | 'xml';

interface MetadataPanelProps {
  book: EpubBook;
  activeTab: EditorTab;
  autoUpdateModified: boolean;
  opfXml: string;
  tokens: EInkTokens;
  tr: Translations;
  onTabChange: (tab: EditorTab) => void;
  onMutateBook: (fn: (prev: EpubBook) => EpubBook) => void;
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
  tokens,
  tr,
  onTabChange,
  onMutateBook,
  onCloseBook,
}: MetadataPanelProps) {
  const { isDark, panelBorder, dividerClass, mutedClass, inputClass, secondaryBtn, primaryBtn } =
    tokens;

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
  const modifiedStamp = getMetaProperty(book.opf, 'dcterms:modified');

  const moveTag = (index: number, delta: number) => {
    const target = index + delta;
    if (target < 0 || target >= book.opf.metadata.length) return;
    onMutateBook((prev) => {
      const metadata = [...prev.opf.metadata];
      const [item] = metadata.splice(index, 1);
      metadata.splice(target, 0, item);
      return { ...prev, opf: { ...prev.opf, metadata } };
    });
  };

  return (
    <div className={`border p-4 flex flex-col min-w-0 ${panelBorder}`}>
      <div className="flex flex-wrap items-center justify-between gap-2 pb-2.5 border-b border-current/20">
        <div className="flex items-center gap-1">
          {(
            [
              ['metadata', tr.tab_metadata],
              ['tags', `${tr.tab_all_tags} (${book.opf.metadata.length})`],
              ['xml', tr.tab_opf_xml],
            ] as const
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              onClick={() => onTabChange(id)}
              className={`px-3 py-1 text-xs border rounded-none transition-colors cursor-pointer whitespace-nowrap ${
                activeTab === id ? `${primaryBtn} font-bold` : secondaryBtn
              }`}
            >
              {label}
            </button>
          ))}
        </div>

        <button
          type="button"
          onClick={onCloseBook}
          className={`text-xs underline-offset-2 hover:underline cursor-pointer ${mutedClass}`}
        >
          {tr.btn_close_book}
        </button>
      </div>

      {activeTab === 'metadata' && (
        <div className="pt-4 space-y-4 overflow-y-auto max-h-[600px] pr-1">
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <label className="block space-y-1">
              <span className="text-xs font-bold">Title (dc:title)</span>
              <input
                type="text"
                value={titleMainEntry?.value ?? ''}
                onChange={(e) =>
                  onMutateBook((prev) => ({
                    ...prev,
                    opf: setFirstDc(prev.opf, 'dc:title', e.target.value),
                  }))
                }
                className={`w-full px-2.5 py-1.5 text-xs border rounded-none ${inputClass}`}
              />
            </label>

            <label className="block space-y-1">
              <span className="text-xs font-bold">Subtitle (EPUB 3 refinement)</span>
              <input
                type="text"
                value={titleSubEntry?.value ?? ''}
                onChange={(e) => {
                  const val = e.target.value;
                  onMutateBook((prev) => {
                    const main = prev.opf.metadata.find(
                      (m) => m.kind === 'dc' && m.name === 'dc:title',
                    );
                    const sub = prev.opf.metadata.find(
                      (m) =>
                        m.kind === 'dc' &&
                        m.name === 'dc:title' &&
                        m.uid !== main?.uid,
                    );
                    if (sub) {
                      return {
                        ...prev,
                        opf: {
                          ...prev.opf,
                          metadata: prev.opf.metadata.map((m) =>
                            m.uid === sub.uid ? { ...m, value: val } : m,
                          ),
                        },
                      };
                    }
                    const uid = prev.opf.nextUid;
                    const subId = 'title-sub';
                    return {
                      ...prev,
                      opf: {
                        ...prev.opf,
                        nextUid: uid + 2,
                        metadata: [
                          ...prev.opf.metadata,
                          {
                            uid,
                            kind: 'dc',
                            name: 'dc:title',
                            value: val,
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
                      },
                    };
                  });
                }}
                className={`w-full px-2.5 py-1.5 text-xs border rounded-none ${inputClass}`}
              />
            </label>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-[1fr_140px_1fr] gap-3">
            <label className="block space-y-1">
              <span className="text-xs font-bold">Creator / Author (dc:creator)</span>
              <input
                type="text"
                value={creatorEntry?.value ?? ''}
                onChange={(e) =>
                  onMutateBook((prev) => ({
                    ...prev,
                    opf: setFirstDc(prev.opf, 'dc:creator', e.target.value),
                  }))
                }
                className={`w-full px-2.5 py-1.5 text-xs border rounded-none ${inputClass}`}
              />
            </label>

            <label className="block space-y-1">
              <span className="text-xs font-bold">MARC Role</span>
              <select
                value={creatorRole}
                onChange={(e) =>
                  onMutateBook((prev) => ({
                    ...prev,
                    opf: withCreatorRefinement(prev.opf, 'role', e.target.value),
                  }))
                }
                className={`w-full px-2 py-1.5 text-xs border rounded-none ${inputClass}`}
              >
                {MARC_RELATORS.map(([code, label]) => (
                  <option key={code} value={code}>
                    {code} — {label}
                  </option>
                ))}
              </select>
            </label>

            <label className="block space-y-1">
              <span className="text-xs font-bold">File-As (Sort Name)</span>
              <input
                type="text"
                value={creatorFileAs}
                placeholder="Lindholm, Henrik"
                onChange={(e) =>
                  onMutateBook((prev) => ({
                    ...prev,
                    opf: withCreatorRefinement(prev.opf, 'file-as', e.target.value),
                  }))
                }
                className={`w-full px-2.5 py-1.5 text-xs border rounded-none ${inputClass}`}
              />
            </label>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
            <label className="block space-y-1">
              <span className="text-xs font-bold">Language (BCP 47)</span>
              <input
                type="text"
                value={getFirstDc(book.opf, 'dc:language')}
                onChange={(e) =>
                  onMutateBook((prev) => ({
                    ...prev,
                    opf: setFirstDc(prev.opf, 'dc:language', e.target.value),
                  }))
                }
                className={`w-full px-2.5 py-1.5 text-xs font-mono border rounded-none ${inputClass}`}
              />
            </label>

            <label className="block space-y-1">
              <span className="text-xs font-bold">Identifier (ISBN / UUID)</span>
              <input
                type="text"
                value={getFirstDc(book.opf, 'dc:identifier')}
                onChange={(e) =>
                  onMutateBook((prev) => ({
                    ...prev,
                    opf: setFirstDc(prev.opf, 'dc:identifier', e.target.value),
                  }))
                }
                className={`w-full px-2.5 py-1.5 text-xs font-mono border rounded-none ${inputClass}`}
              />
            </label>

            <label className="block space-y-1">
              <span className="text-xs font-bold">Publication Date</span>
              <input
                type="text"
                value={getFirstDc(book.opf, 'dc:date')}
                placeholder="YYYY-MM-DD"
                onChange={(e) =>
                  onMutateBook((prev) => ({
                    ...prev,
                    opf: setFirstDc(prev.opf, 'dc:date', e.target.value),
                  }))
                }
                className={`w-full px-2.5 py-1.5 text-xs font-mono tabular-nums border rounded-none ${inputClass}`}
              />
            </label>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <label className="block space-y-1">
              <span className="text-xs font-bold">Publisher (dc:publisher)</span>
              <input
                type="text"
                value={getFirstDc(book.opf, 'dc:publisher')}
                onChange={(e) =>
                  onMutateBook((prev) => ({
                    ...prev,
                    opf: setFirstDc(prev.opf, 'dc:publisher', e.target.value),
                  }))
                }
                className={`w-full px-2.5 py-1.5 text-xs border rounded-none ${inputClass}`}
              />
            </label>

            <label className="block space-y-1">
              <span className="text-xs font-bold">Rights (dc:rights)</span>
              <input
                type="text"
                value={getFirstDc(book.opf, 'dc:rights')}
                onChange={(e) =>
                  onMutateBook((prev) => ({
                    ...prev,
                    opf: setFirstDc(prev.opf, 'dc:rights', e.target.value),
                  }))
                }
                className={`w-full px-2.5 py-1.5 text-xs border rounded-none ${inputClass}`}
              />
            </label>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-[1fr_110px] gap-3">
            <label className="block space-y-1">
              <span className="text-xs font-bold">
                Series / Collection (
                {book.opf.version === '3.0' ? 'belongs-to-collection' : 'calibre:series'})
              </span>
              <input
                type="text"
                value={series.name}
                onChange={(e) =>
                  onMutateBook((prev) => ({
                    ...prev,
                    opf: setSeriesInfo(prev.opf, e.target.value, series.position),
                  }))
                }
                className={`w-full px-2.5 py-1.5 text-xs border rounded-none ${inputClass}`}
              />
            </label>

            <label className="block space-y-1">
              <span className="text-xs font-bold">Position</span>
              <input
                type="text"
                value={series.position}
                onChange={(e) =>
                  onMutateBook((prev) => ({
                    ...prev,
                    opf: setSeriesInfo(prev.opf, series.name, e.target.value),
                  }))
                }
                className={`w-full px-2.5 py-1.5 text-xs font-mono tabular-nums border rounded-none ${inputClass}`}
              />
            </label>
          </div>

          <label className="block space-y-1">
            <span className="text-xs font-bold">Subjects / Tags (comma-separated)</span>
            <input
              type="text"
              value={subjectsCsv}
              onChange={(e) => {
                const parts = e.target.value
                  .split(',')
                  .map((s) => s.trim())
                  .filter(Boolean);
                onMutateBook((prev) => {
                  let nextUid = prev.opf.nextUid;
                  const kept = prev.opf.metadata.filter(
                    (m) => !(m.kind === 'dc' && m.name === 'dc:subject'),
                  );
                  const added: MetaEntry[] = parts.map((val) => ({
                    uid: nextUid++,
                    kind: 'dc',
                    name: 'dc:subject',
                    value: val,
                    attrs: {},
                  }));
                  return {
                    ...prev,
                    opf: { ...prev.opf, metadata: [...kept, ...added], nextUid },
                  };
                });
              }}
              className={`w-full px-2.5 py-1.5 text-xs border rounded-none ${inputClass}`}
            />
          </label>

          <label className="block space-y-1">
            <span className="text-xs font-bold">Description / Synopsis (dc:description)</span>
            <textarea
              rows={3}
              value={getFirstDc(book.opf, 'dc:description')}
              onChange={(e) =>
                onMutateBook((prev) => ({
                  ...prev,
                  opf: setFirstDc(prev.opf, 'dc:description', e.target.value),
                }))
              }
              className={`w-full px-2.5 py-1.5 text-xs border rounded-none resize-y ${inputClass}`}
            />
          </label>

          {book.opf.version === '3.0' && (
            <div
              className={`pt-2 border-t flex flex-wrap items-center justify-between gap-2 text-[11px] font-mono tabular-nums ${dividerClass} ${mutedClass}`}
            >
              <span>dcterms:modified: {modifiedStamp || 'Not set'}</span>
              <span>
                {autoUpdateModified
                  ? 'Auto-updates to UTC on save'
                  : 'Manual timestamp mode'}
              </span>
            </div>
          )}
        </div>
      )}

      {activeTab === 'tags' && (
        <div className="pt-3 flex flex-col min-h-0 flex-1">
          <div className="flex items-center gap-2 mb-3">
            <button
              type="button"
              onClick={() =>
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
                }))
              }
              className={`inline-flex items-center gap-1 px-2.5 py-1 text-xs border rounded-none cursor-pointer ${secondaryBtn}`}
            >
              <Plus className="w-3 h-3" />
              <span>Add Dublin Core</span>
            </button>
            <button
              type="button"
              onClick={() =>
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
                }))
              }
              className={`inline-flex items-center gap-1 px-2.5 py-1 text-xs border rounded-none cursor-pointer ${secondaryBtn}`}
            >
              <Plus className="w-3 h-3" />
              <span>Add &lt;meta&gt;</span>
            </button>
          </div>

          <div className="overflow-y-auto max-h-[540px] divide-y divide-current/15 border border-current/25">
            {book.opf.metadata.map((entry, idx) => {
              const isContentAttr = entry.kind === 'meta' && 'content' in entry.attrs;
              const attrSummary = Object.entries(entry.attrs)
                .filter(([k]) => k !== 'content')
                .map(([k, v]) => `${k}="${v}"`)
                .join(' ');
              return (
                <div
                  key={entry.uid}
                  className="p-2 flex flex-wrap sm:flex-nowrap items-center gap-2 text-xs"
                >
                  <div className="w-36 shrink-0">
                    <div className="font-mono font-bold truncate">{entry.name}</div>
                    {attrSummary && (
                      <div className={`font-mono text-[10px] truncate ${mutedClass}`}>
                        {attrSummary}
                      </div>
                    )}
                  </div>
                  <input
                    type="text"
                    value={isContentAttr ? entry.attrs.content ?? '' : entry.value}
                    onChange={(e) => {
                      const val = e.target.value;
                      onMutateBook((prev) => ({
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
                      }));
                    }}
                    className={`flex-1 min-w-[140px] px-2 py-1 text-xs font-mono border rounded-none ${inputClass}`}
                  />
                  <div className="flex items-center gap-1 shrink-0">
                    <button
                      type="button"
                      onClick={() => moveTag(idx, -1)}
                      disabled={idx === 0}
                      aria-label="Move up"
                      className={`p-1 border rounded-none cursor-pointer ${secondaryBtn}`}
                    >
                      <ArrowUp className="w-3 h-3" />
                    </button>
                    <button
                      type="button"
                      onClick={() => moveTag(idx, 1)}
                      disabled={idx === book.opf.metadata.length - 1}
                      aria-label="Move down"
                      className={`p-1 border rounded-none cursor-pointer ${secondaryBtn}`}
                    >
                      <ArrowDown className="w-3 h-3" />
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
                      aria-label="Delete tag"
                      className={`p-1 border rounded-none cursor-pointer ${secondaryBtn}`}
                    >
                      <Trash2 className="w-3 h-3" />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}

      {activeTab === 'xml' && (
        <div className="pt-3 flex flex-col flex-1 min-h-0">
          <div className={`flex items-center justify-between text-[11px] font-mono mb-2 ${mutedClass}`}>
            <span className="inline-flex items-center gap-1.5">
              <Code2 className="w-3.5 h-3.5" />
              <span>{book.opfPath}</span>
            </span>
            <span>Serialized OPF preview</span>
          </div>
          <pre
            className={`p-3 border font-mono text-[11px] leading-relaxed overflow-auto max-h-[540px] flex-1 ${
              isDark
                ? 'border-white/30 bg-black text-white'
                : 'border-black/25 bg-neutral-50 text-black'
            }`}
          >
            <code>{opfXml}</code>
          </pre>
        </div>
      )}
    </div>
  );
}
