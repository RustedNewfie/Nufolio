import { useMemo, useState } from 'react';
import { Check, Copy, FileCode, Search } from 'lucide-react';
import { RUST_SOURCE_FILES, type SourceFileEntry } from './rustFiles';

const GROUPS: ReadonlyArray<'All' | SourceFileEntry['group']> = [
  'All',
  'Rust App',
  'Tests',
  'Packaging & CI',
  'Docs',
];

export function SourceExplorerView() {
  const [selectedPath, setSelectedPath] = useState<string>(
    RUST_SOURCE_FILES[0]?.path ?? '',
  );
  const [group, setGroup] = useState<'All' | SourceFileEntry['group']>('All');
  const [query, setQuery] = useState('');
  const [copied, setCopied] = useState(false);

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
    <div className="border border-black bg-white rounded-none overflow-hidden font-eink">
      <div className="px-4 py-3 border-b border-black flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2 text-xs">
          <FileCode className="w-4 h-4 shrink-0" />
          <span className="font-bold">Nufolio Rust Repository</span>
          <span aria-hidden="true">·</span>
          <span className="font-mono tabular-nums text-neutral-600">
            {RUST_SOURCE_FILES.length} files
          </span>
        </div>

        <div className="flex items-center gap-1 flex-wrap">
          {GROUPS.map((g) => (
            <button
              key={g}
              type="button"
              onClick={() => setGroup(g)}
              className={`px-2.5 py-1 text-xs border rounded-none transition-colors cursor-pointer whitespace-nowrap ${
                group === g
                  ? 'bg-black text-white border-black font-bold'
                  : 'bg-white text-black border-black/30 hover:border-black'
              }`}
            >
              {g}
            </button>
          ))}
        </div>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-[290px_1fr] min-h-[580px]">
        <aside className="border-b lg:border-b-0 lg:border-r border-black flex flex-col">
          <div className="p-2.5 border-b border-black/20">
            <div className="relative">
              <Search className="w-3.5 h-3.5 absolute left-2.5 top-1/2 -translate-y-1/2 text-neutral-500" />
              <input
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Filter files or symbols…"
                className="w-full pl-8 pr-2.5 py-1.5 text-xs border border-black rounded-none bg-white text-black focus:outline-none"
              />
            </div>
          </div>

          <div className="overflow-y-auto max-h-[520px] divide-y divide-black/10">
            {filtered.map((file) => {
              const isSelected = activeFile?.path === file.path;
              return (
                <button
                  key={file.path}
                  type="button"
                  onClick={() => setSelectedPath(file.path)}
                  className={`w-full text-left px-3 py-2 text-xs transition-colors cursor-pointer ${
                    isSelected
                      ? 'bg-black text-white font-bold'
                      : 'hover:bg-neutral-100 text-black'
                  }`}
                >
                  <div className="font-mono truncate">{file.path}</div>
                  <div
                    className={`text-[11px] tabular-nums mt-0.5 ${
                      isSelected ? 'text-neutral-300' : 'text-neutral-500'
                    }`}
                  >
                    {file.group} · {file.content.split('\n').length} lines
                  </div>
                </button>
              );
            })}
            {filtered.length === 0 && (
              <div className="p-4 text-xs text-neutral-500">No files match &ldquo;{query}&rdquo;.</div>
            )}
          </div>
        </aside>

        <section className="flex flex-col min-w-0">
          {activeFile ? (
            <>
              <div className="px-4 py-2.5 border-b border-black/20 flex items-center justify-between gap-4 bg-neutral-50">
                <div className="font-mono text-xs font-bold truncate">
                  {activeFile.path}
                </div>
                <button
                  type="button"
                  onClick={handleCopy}
                  className="inline-flex items-center gap-1.5 px-3 py-1 text-xs border border-black rounded-none bg-white hover:bg-neutral-200 transition-colors cursor-pointer whitespace-nowrap shrink-0"
                >
                  {copied ? (
                    <>
                      <Check className="w-3.5 h-3.5" />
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
              <pre className="p-4 text-xs leading-relaxed font-mono overflow-auto max-h-[540px] bg-white text-black">
                <code>{activeFile.content}</code>
              </pre>
            </>
          ) : (
            <div className="p-8 text-xs text-neutral-500">Select a file to inspect source.</div>
          )}
        </section>
      </div>
    </div>
  );
}
