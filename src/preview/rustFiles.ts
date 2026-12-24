import JSZip from 'jszip';

export interface SourceFileEntry {
  path: string;
  content: string;
  group: 'Rust App' | 'Tests' | 'Packaging & CI' | 'Docs';
}

const rootRust = import.meta.glob(
  [
    '/Cargo.toml',
    '/build.rs',
    '/src/*.rs',
    '/src/app/*.rs',
    '/src/i18n/*.rs',
    '/tests/*.rs',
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
  { query: '?raw', import: 'default', eager: true },
) as Record<string, string>;

function classify(path: string): SourceFileEntry['group'] {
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

export const RUST_SOURCE_FILES: SourceFileEntry[] = Object.entries(rootRust)
  .map(([fullPath, content]) => {
    const clean = fullPath.replace(/^\/+/, '');
    return {
      path: clean,
      content,
      group: classify(clean),
    };
  })
  .sort((a, b) => a.path.localeCompare(b.path));

export async function downloadRustSourceArchive(): Promise<void> {
  const zip = new JSZip();
  for (const file of RUST_SOURCE_FILES) {
    zip.file(`Nufolio-v0.0.7/${file.path}`, file.content);
  }
  const blob = await zip.generateAsync({
    type: 'blob',
    compression: 'DEFLATE',
    compressionOptions: { level: 9 },
  });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = 'Nufolio-v0.0.7-rust-source.zip';
  document.body.appendChild(a);
  a.click();
  a.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}
