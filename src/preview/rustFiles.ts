import JSZip from 'jszip';
import { triggerBlobDownload } from './download';

export interface SourceFileManifestEntry {
  path: string;
  group: 'Rust App' | 'Tests' | 'Packaging & CI' | 'Docs';
}

export interface SourceFileEntry extends SourceFileManifestEntry {
  content: string;
}

const rawLoaders = import.meta.glob<string>(
  [
    '/Cargo.toml',
    '/build.rs',
    '/src/*.rs',
    '/src/app/*.rs',
    '/src/i18n/*.rs',
    '/tests/*.rs',
    '/tests/fixtures/*.tsv',
    '/fuzz/Cargo.toml',
    '/fuzz/fuzz_targets/*.rs',
    '/scripts/*.sh',
    '/scripts/*.ps1',
    '/scripts/*.mjs',
    '/installer/windows/*.iss',
    '/installer/linux/*',
    '/.github/workflows/*.yml',
    '/README.md',
    '/CHANGELOG.md',
    '/SKILL.md',
    '/USER_GUIDE.md',
  ],
  { query: '?raw', import: 'default', eager: false },
);

function classify(path: string): SourceFileManifestEntry['group'] {
  if (path.startsWith('tests/') || path.startsWith('fuzz/')) return 'Tests';
  if (
    path.startsWith('scripts/') ||
    path.startsWith('installer/') ||
    path.startsWith('.github/')
  ) {
    return 'Packaging & CI';
  }
  if (path.endsWith('.md')) return 'Docs';
  return 'Rust App';
}

const loaderByPath = new Map<string, () => Promise<string>>();
const contentCache = new Map<string, string>();

export const RUST_SOURCE_MANIFEST: SourceFileManifestEntry[] = Object.entries(rawLoaders)
  .map(([fullPath, loader]) => {
    const clean = fullPath.replace(/^\/+/, '');
    loaderByPath.set(clean, loader);
    return { path: clean, group: classify(clean) };
  })
  .sort((a, b) => a.path.localeCompare(b.path));

export async function loadRustSourceFile(path: string): Promise<string> {
  const cached = contentCache.get(path);
  if (cached !== undefined) return cached;
  const loader = loaderByPath.get(path);
  if (!loader) {
    throw new Error(`Unknown source file: ${path}`);
  }
  const content = await loader();
  contentCache.set(path, content);
  return content;
}

export async function loadAllRustSourceFiles(): Promise<SourceFileEntry[]> {
  return Promise.all(
    RUST_SOURCE_MANIFEST.map(async (entry) => ({
      ...entry,
      content: await loadRustSourceFile(entry.path),
    })),
  );
}

export async function downloadRustSourceArchive(): Promise<void> {
  const files = await loadAllRustSourceFiles();
  const version = __APP_VERSION__;
  const zip = new JSZip();
  for (const file of files) {
    zip.file(`Nufolio-v${version}/${file.path}`, file.content);
  }
  const blob = await zip.generateAsync({
    type: 'blob',
    compression: 'DEFLATE',
    compressionOptions: { level: 9 },
  });
  triggerBlobDownload(blob, `Nufolio-v${version}-rust-source.zip`, 1000);
}
