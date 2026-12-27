import { useEffect, useMemo, useRef, useState } from 'react';
import { Check, Copy, FileCode, Search, X } from 'lucide-react';
import { type LangCode, fillTemplate, getPreviewUiText } from './i18n';
import {
  RUST_SOURCE_MANIFEST,
  type SourceFileManifestEntry,
  loadRustSourceFile,
} from './rustFiles';
import { getEInkTokens } from './themeTokens';

const GROUPS: ReadonlyArray<'All' | SourceFileManifestEntry['group']> = [
  'All',
  'Rust App',
  'Tests',
  'Packaging & CI',
  'Docs',
];

interface SourceExplorerViewProps {
  isDark?: boolean;
  lang?: LangCode;
}

export function SourceExplorerView({ isDark = false, lang = 'en' }: SourceExplorerViewProps) {
  const [selectedPath, setSelectedPath] = useState<string>(
    RUST_SOURCE_MANIFEST[0]?.path ?? '',
  );
  const [group, setGroup] = useState<'All' | SourceFileManifestEntry['group']>('All');
  const [query, setQuery] = useState('');
  const [copied, setCopied] = useState(false);
  const [copyError, setCopyError] = useState(false);
  const [activeContent, setActiveContent] = useState<string>('');
  const [loadingFile, setLoadingFile] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const copyTimerRef = useRef<number | null>(null);

  const ui = getPreviewUiText(lang);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  const { frameClass, dividerClass, subtleSurface, mutedClass, inputClass, secondaryBtn } =
    getEInkTokens(isDark);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return RUST_SOURCE_MANIFEST.filter((file) => {
      if (group !== 'All' && file.group !== group) return false;
      if (q && !file.path.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [group, query]);

  const activeFile =
    filtered.find((f) => f.path === selectedPath) ?? filtered[0] ?? null;

  useEffect(() => {
    if (!activeFile) {
      setActiveContent('');
      setLoadError(null);
      return;
    }
    let cancelled = false;
    setLoadingFile(true);
    setLoadError(null);
    loadRustSourceFile(activeFile.path)
      .then((content) => {
        if (!cancelled) setActiveContent(content);
      })
      .catch((err) => {
        if (!cancelled) {
          setActiveContent('');
          setLoadError(err instanceof Error ? err.message : String(err));
        }
      })
      .finally(() => {
        if (!cancelled) setLoadingFile(false);
      });
    return () => {
      cancelled = true;
    };
  }, [activeFile?.path]);

  const handleCopy = async () => {
    if (!activeFile || !activeContent) return;
    try {
      await navigator.clipboard.writeText(activeContent);
      setCopyError(false);
      setCopied(true);
      if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
      copyTimerRef.current = window.setTimeout(() => {
        setCopied(false);
        copyTimerRef.current = null;
      }, 1500);
    } catch {
      setCopied(false);
      setCopyError(true);
      if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
      copyTimerRef.current = window.setTimeout(() => {
        setCopyError(false);
        copyTimerRef.current = null;
      }, 2000);
    }
  };

  return (
    <div className={`border-[1.5px] rounded-none overflow-hidden font-eink ${frameClass}`}>
      <div
        className={`px-5 py-3 border-b flex flex-wrap items-center justify-between gap-4 ${dividerClass}`}
      >
        <div className="flex items-center gap-2.5 text-sm">
          <FileCode className="w-4 h-4 shrink-0" aria-hidden="true" />
          <span className="font-bold">{ui.rustRepoTitle}</span>
          <span aria-hidden="true">·</span>
          <span
            aria-live="polite"
            className={`font-mono text-xs tabular-nums ${mutedClass}`}
          >
            {fillTemplate(ui.filesCount, {
              shown: filtered.length,
              total: RUST_SOURCE_MANIFEST.length,
            })}
          </span>
        </div>

        <div
          role="group"
          aria-label={ui.sourceGroupsAria}
          className={`inline-flex items-center p-1 border flex-wrap gap-1 ${
            isDark ? 'border-white/30 bg-neutral-950' : 'border-black/25 bg-neutral-100'
          }`}
        >
          {GROUPS.map((g) => {
            const active = group === g;
            return (
              <button
                key={g}
                type="button"
                aria-pressed={active}
                onClick={() => setGroup(g)}
                className={`px-2.5 py-1 min-h-[30px] text-xs font-bold rounded-none transition-colors cursor-pointer whitespace-nowrap ui-press ui-focus ${
                  active
                    ? isDark
                      ? 'bg-white text-black'
                      : 'bg-black text-white'
                    : isDark
                      ? 'text-neutral-300 hover:text-white'
                      : 'text-neutral-700 hover:text-black'
                }`}
              >
                {ui.groups[g]}
              </button>
            );
          })}
        </div>
      </div>

      <div
        className={`grid grid-cols-1 lg:grid-cols-[300px_1fr] lg:divide-x ${
          isDark ? 'divide-white/20' : 'divide-black/15'
        } min-h-[600px]`}
      >
        <aside className={`border-b lg:border-b-0 flex flex-col ${dividerClass}`}>
          <div className={`p-3 border-b ${dividerClass}`}>
            <div className="relative">
              <Search
                className={`w-4 h-4 absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none ${mutedClass}`}
                aria-hidden="true"
              />
              <input
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder={ui.filterPlaceholder}
                aria-label={ui.filterPlaceholder}
                className={`w-full pl-9 ${query ? 'pr-10' : 'pr-3'} py-2 min-h-[38px] text-xs border rounded-none ${inputClass}`}
              />
              {query && (
                <button
                  type="button"
                  onClick={() => setQuery('')}
                  aria-label={ui.clearFilter}
                  title={ui.clearFilter}
                  className={`absolute right-1.5 top-1/2 -translate-y-1/2 inline-flex items-center justify-center w-7 h-7 cursor-pointer ui-focus ${mutedClass}`}
                >
                  <X className="w-3.5 h-3.5" aria-hidden="true" />
                </button>
              )}
            </div>
          </div>

          <div
            className={`overflow-y-auto max-h-[540px] divide-y ${
              isDark ? 'divide-white/10' : 'divide-black/10'
            }`}
          >
            {filtered.map((file) => {
              const isSelected = activeFile?.path === file.path;
              return (
                <button
                  key={file.path}
                  type="button"
                  aria-pressed={isSelected}
                  onClick={() => setSelectedPath(file.path)}
                  className={`w-full text-left px-3.5 py-2.5 text-xs transition-colors cursor-pointer ui-focus ${
                    isSelected
                      ? isDark
                        ? 'bg-white text-black font-bold'
                        : 'bg-black text-white font-bold'
                      : isDark
                        ? 'hover:bg-neutral-900 text-white'
                        : 'hover:bg-neutral-100 text-black'
                  }`}
                >
                  <div className="font-mono truncate" title={file.path}>
                    {file.path}
                  </div>
                  <div
                    className={`text-xs tabular-nums mt-0.5 ${
                      isSelected
                        ? isDark
                          ? 'text-neutral-700'
                          : 'text-neutral-300'
                        : mutedClass
                    }`}
                  >
                    {ui.groups[file.group]}
                  </div>
                </button>
              );
            })}
            {filtered.length === 0 && (
              <div className={`p-5 text-xs ${mutedClass}`}>
                {fillTemplate(ui.noFilesMatch, { query })}
              </div>
            )}
          </div>
        </aside>

        <section className="flex flex-col min-w-0">
          {activeFile ? (
            <>
              <div
                className={`px-4 py-2.5 border-b flex items-center justify-between gap-4 ${dividerClass} ${subtleSurface}`}
              >
                <div className="font-mono text-xs font-bold truncate" title={activeFile.path}>
                  {activeFile.path}
                </div>
                <button
                  type="button"
                  onClick={handleCopy}
                  aria-live="polite"
                  disabled={loadingFile || !activeContent}
                  className={`inline-flex items-center gap-1.5 px-3 py-1.5 min-h-[34px] text-xs font-bold border rounded-none cursor-pointer whitespace-nowrap shrink-0 disabled:opacity-50 ${secondaryBtn}`}
                >
                  {copied ? (
                    <>
                      <Check className="w-3.5 h-3.5 ui-pop" aria-hidden="true" />
                      <span>{ui.copied}</span>
                    </>
                  ) : copyError ? (
                    <span className="text-red-700 dark:text-red-400">{ui.copyFailed}</span>
                  ) : (
                    <>
                      <Copy className="w-3.5 h-3.5" aria-hidden="true" />
                      <span>{ui.copy}</span>
                    </>
                  )}
                </button>
              </div>
              {loadingFile ? (
                <div role="status" aria-live="polite" className={`p-6 text-xs font-mono ${mutedClass}`}>
                  {ui.loadingSource}
                </div>
              ) : loadError ? (
                <div role="alert" className="p-6 text-xs text-red-700 dark:text-red-400">
                  {fillTemplate(ui.sourceLoadFailed, { err: loadError })}
                </div>
              ) : (
                <pre
                  tabIndex={0}
                  role="region"
                  aria-label={activeFile.path}
                  className="p-4 text-xs leading-relaxed font-mono overflow-auto max-h-[550px] ui-focus"
                >
                  <code>{activeContent}</code>
                </pre>
              )}
            </>
          ) : (
            <div className={`p-8 text-xs ${mutedClass}`}>{ui.selectFile}</div>
          )}
        </section>
      </div>
    </div>
  );
}

