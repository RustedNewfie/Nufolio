import { useMemo, useState } from 'react';
import { Check, Copy, FileCode, Search } from 'lucide-react';
import { RUST_SOURCE_FILES, type SourceFileEntry } from './rustFiles';
import { getEInkTokens } from './themeTokens';

const GROUPS: ReadonlyArray<'All' | SourceFileEntry['group']> = [
  'All',
  'Rust App',
  'Tests',
  'Packaging & CI',
  'Docs',
];

interface SourceExplorerViewProps {
  isDark?: boolean;
}

export function SourceExplorerView({ isDark = false }: SourceExplorerViewProps) {
  const [selectedPath, setSelectedPath] = useState<string>(
    RUST_SOURCE_FILES[0]?.path ?? '',
  );
  const [group, setGroup] = useState<'All' | SourceFileEntry['group']>('All');
  const [query, setQuery] = useState('');
  const [copied, setCopied] = useState(false);

  const { frameClass, dividerClass, subtleSurface, mutedClass, inputClass, secondaryBtn } =
    getEInkTokens(isDark);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return RUST_SOURCE_FILES.filter((file) => {
      if (group !== 'All' && file.group !== group) return false;
      if (q && !file.path.toLowerCase().includes(q) && !file.content.toLowerCase().includes(q)) {
        return false;
      }
      return true;
    });
  }, [group, query]);

  const activeFile =
    filtered.find((f) => f.path === selectedPath) ?? filtered[0] ?? null;

  const handleCopy = async () => {
    if (!activeFile) return;
    try {
      await navigator.clipboard.writeText(activeFile.content);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      // Ignore clipboard failures in restricted iframes
    }
  };

  return (
    <div className={`border-[1.5px] rounded-none overflow-hidden font-eink ${frameClass}`}>
      <div
        className={`px-5 py-3 border-b flex flex-wrap items-center justify-between gap-4 ${dividerClass}`}
      >
        <div className="flex items-center gap-2.5 text-sm">
          <FileCode className="w-4 h-4 shrink-0" aria-hidden="true" />
          <span className="font-bold">Nufolio Rust Repository</span>
          <span aria-hidden="true">·</span>
          <span className={`font-mono text-xs tabular-nums ${mutedClass}`}>
            {RUST_SOURCE_FILES.length} files
          </span>
        </div>

        <div
          role="tablist"
          aria-label="Source File Groups"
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
                role="tab"
                aria-selected={active}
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
                {g}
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
                placeholder="Filter files or symbols…"
                aria-label="Filter files or symbols"
                className={`w-full pl-9 pr-3 py-2 min-h-[38px] text-xs border rounded-none ${inputClass}`}
              />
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
                  <div className="font-mono truncate">{file.path}</div>
                  <div
                    className={`text-xs tabular-nums mt-0.5 ${
                      isSelected
                        ? isDark
                          ? 'text-neutral-700'
                          : 'text-neutral-300'
                        : mutedClass
                    }`}
                  >
                    {file.group} · {file.content.split('\n').length} lines
                  </div>
                </button>
              );
            })}
            {filtered.length === 0 && (
              <div className={`p-5 text-xs ${mutedClass}`}>
                No files match &ldquo;{query}&rdquo;.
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
                <div className="font-mono text-xs font-bold truncate">
                  {activeFile.path}
                </div>
                <button
                  type="button"
                  onClick={handleCopy}
                  className={`inline-flex items-center gap-1.5 px-3 py-1.5 min-h-[34px] text-xs font-bold border rounded-none cursor-pointer whitespace-nowrap shrink-0 ${secondaryBtn}`}
                >
                  {copied ? (
                    <>
                      <Check className="w-3.5 h-3.5 ui-pop" />
                      <span>Copied</span>
                    </>
                  ) : (
                    <>
                      <Copy className="w-3.5 h-3.5" />
                      <span>Copy</span>
                    </>
                  )}
                </button>
              </div>
              <pre className="p-4 text-xs leading-relaxed font-mono overflow-auto max-h-[550px]">
                <code>{activeFile.content}</code>
              </pre>
            </>
          ) : (
            <div className={`p-8 text-xs ${mutedClass}`}>Select a file to inspect source.</div>
          )}
        </section>
      </div>
    </div>
  );
}
