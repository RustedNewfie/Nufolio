import JSZip from 'jszip';
import {
  type LangCode,
  type Translations,
  detectSystemLanguage,
  fillTemplate,
  getTranslations,
  languageFromLocale,
} from './i18n';

export type AppTheme = 'light' | 'dark';
export type EpubVersion = '2.0' | '3.0';
export type MetaKind = 'dc' | 'meta' | 'link' | 'other';

export interface MetaEntry {
  uid: number;
  kind: MetaKind;
  name: string;
  value: string;
  attrs: Record<string, string>;
}

export interface ManifestItem {
  id: string;
  href: string;
  mediaType: string;
  properties?: string;
  extraAttrs?: Record<string, string>;
}

export interface NestedMetaXmlEntry {
  value: string;
  attrsJson: string;
  rawXml: string;
}

export interface OpfDocument {
  version: EpubVersion;
  packageAttrs: Record<string, string>;
  metadataAttrs: Record<string, string>;
  /** Attributes on <manifest> itself, preserved (NO2-10). */
  manifestAttrs?: Record<string, string>;
  metadata: MetaEntry[];
  manifest: ManifestItem[];
  spineRaw: string;
  guideRaw: string | null;
  extraSectionsRaw?: string[];
  nestedMetaXml?: Record<number, NestedMetaXmlEntry>;
  nestedFlattenWarnings?: string[];
  nextUid: number;
}

export interface ImageAsset {
  id: string;
  href: string;
  archivePath: string;
  mediaType: string;
  sizeBytes: number;
  width?: number;
  height?: number;
  isCover: boolean;
  isOrphan: boolean;
  xhtmlRefs: number;
  objectUrl: string;
}

export interface BookProtection {
  encryptedEntries: string[];
  obfuscatedFonts: string[];
  hasRights: boolean;
}

export interface EpubBook {
  fileName: string;
  originalSizeBytes: number;
  opfPath: string;
  opf: OpfDocument;
  entries: Map<string, Uint8Array>;
  dirty: boolean;
  /** DRM/encryption/font-obfuscation detected at open (NO2-02). */
  protection?: BookProtection;
  originalIdentifier?: string | null;
}

const FONT_OBFUSCATION_ALGORITHMS = new Set([
  'http://www.idpf.org/2008/embedding',
  'http://ns.adobe.com/pdf/enc#RC',
]);

/** Detects DRM/encryption/font-obfuscation (NO2-02), mirroring Rust. */
export function detectProtection(entries: Map<string, Uint8Array>): BookProtection {
  const protection: BookProtection = {
    encryptedEntries: [],
    obfuscatedFonts: [],
    hasRights: entries.has('META-INF/rights.xml'),
  };
  const xmlBytes = entries.get('META-INF/encryption.xml');
  if (!xmlBytes) return protection;
  let doc: Document;
  try {
    doc = new DOMParser().parseFromString(decodeXmlText(xmlBytes), 'application/xml');
  } catch {
    protection.encryptedEntries.push('META-INF/encryption.xml');
    return protection;
  }
  if (doc.querySelector('parsererror')) {
    protection.encryptedEntries.push('META-INF/encryption.xml');
    return protection;
  }
  // Local-name traversal that works in browsers and the test DOM shim.
  const byLocalName = (root: Element, name: string): Element[] => {
    const out: Element[] = [];
    const walk = (el: Element) => {
      if (el.localName === name) out.push(el);
      for (const child of Array.from(el.children)) walk(child as Element);
    };
    walk(root);
    return out;
  };
  for (const data of byLocalName(doc.documentElement, 'EncryptedData')) {
    const method = byLocalName(data, 'EncryptionMethod')[0];
    const algorithm = method?.getAttribute('Algorithm') ?? '';
    for (const ref of byLocalName(data, 'CipherReference')) {
      const uri = ref.getAttribute('URI')?.trim().replace(/^\/+/, '');
      if (!uri) continue;
      const path = percentDecodePath(uri) ?? uri;
      if (FONT_OBFUSCATION_ALGORITHMS.has(algorithm)) {
        protection.obfuscatedFonts.push(path);
      } else {
        protection.encryptedEntries.push(path);
      }
    }
  }
  return protection;
}

export function protectionBlocksSave(protection?: BookProtection): boolean {
  return Boolean(protection && (protection.hasRights || protection.encryptedEntries.length > 0));
}

export function uniqueIdentifierValue(opf: OpfDocument): string | null {
  const uid = opf.packageAttrs['unique-identifier'];
  if (uid) {
    const entry = opf.metadata.find((m) => m.attrs.id === uid);
    if (entry) return entry.value;
  }
  return opf.metadata.find((m) => m.name === 'dc:identifier')?.value ?? null;
}

export interface Prefs {
  theme: AppTheme;
  language: LangCode;
  autoUpdateModified: boolean;
  writeEpub2CoverMeta: boolean;
}

export interface SaveResult {
  blob: Blob;
  fileName: string;
  originalBytes: number;
  savedBytes: number;
  savingsPct: number;
  entryCount: number;
  opf: OpfDocument;
}

export const MARC_RELATORS: ReadonlyArray<[string, string]> = [
  ['aut', 'Author'],
  ['edt', 'Editor'],
  ['ill', 'Illustrator'],
  ['trl', 'Translator'],
  ['nrt', 'Narrator'],
  ['pht', 'Photographer'],
  ['bkd', 'Book designer'],
  ['cvd', 'Cover designer'],
  ['aui', 'Author of introduction'],
  ['aft', 'Author of afterword'],
  ['ctb', 'Contributor'],
  ['pbl', 'Publisher'],
  ['adp', 'Adapter'],
  ['ann', 'Annotator'],
  ['art', 'Artist'],
  ['cmp', 'Composer'],
  ['cnd', 'Conductor'],
  ['cre', 'Creator'],
  ['dsr', 'Designer'],
  ['fmo', 'Former owner'],
  ['hnr', 'Honoree'],
  ['ive', 'Interviewee'],
  ['ivr', 'Interviewer'],
  ['lbt', 'Librettist'],
  ['lyr', 'Lyricist'],
  ['mus', 'Musician'],
  ['prf', 'Performer'],
  ['prt', 'Printer'],
  ['red', 'Editorial director'],
  ['rsp', 'Respondent'],
  ['sce', 'Scenarist'],
  ['sng', 'Singer'],
  ['spk', 'Speaker'],
  ['ths', 'Thesis advisor'],
  ['wst', 'Writer of supplementary textual content'],
];

export const DEFAULT_PREFS: Prefs = {
  theme: 'light',
  language: 'en',
  autoUpdateModified: true,
  writeEpub2CoverMeta: true,
};

const PREFS_STORAGE_KEY = 'nufolio_prefs_v1';

export function loadPrefs(): Prefs {
  try {
    const raw = window.localStorage.getItem(PREFS_STORAGE_KEY);
    if (!raw) return { ...DEFAULT_PREFS, language: detectSystemLanguage() };
    const parsed = JSON.parse(raw) as Partial<Prefs>;
    const lang = languageFromLocale(parsed.language) ?? detectSystemLanguage();
    return {
      theme: parsed.theme === 'dark' ? 'dark' : 'light',
      language: lang,
      autoUpdateModified:
        typeof parsed.autoUpdateModified === 'boolean'
          ? parsed.autoUpdateModified
          : true,
      writeEpub2CoverMeta:
        typeof parsed.writeEpub2CoverMeta === 'boolean'
          ? parsed.writeEpub2CoverMeta
          : true,
    };
  } catch {
    return { ...DEFAULT_PREFS, language: detectSystemLanguage() };
  }
}

export function savePrefs(prefs: Prefs): void {
  try {
    window.localStorage.setItem(PREFS_STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // Ignore storage quota errors in private preview iframes
  }
}

export function isSafeZipPath(raw: string): boolean {
  if (!raw || raw.includes('\0') || raw.includes('\\') || raw.startsWith('/')) {
    return false;
  }
  if (/^[a-zA-Z]:/.test(raw)) return false;
  return !raw.split('/').some((seg) => seg === '..');
}

function hexVal(code: number): number | null {
  if (code >= 0x30 && code <= 0x39) return code - 0x30;
  if (code >= 0x61 && code <= 0x66) return code - 0x61 + 10;
  if (code >= 0x41 && code <= 0x46) return code - 0x41 + 10;
  return null;
}

/** Strictly percent-decodes a URI path reference into UTF-8, returning null on invalid escapes. */
export function percentDecodePath(raw: string): string | null {
  if (!raw.includes('%')) return raw;
  const bytes: number[] = [];
  for (let i = 0; i < raw.length; i++) {
    const ch = raw.charCodeAt(i);
    if (ch === 0x25) {
      if (i + 2 >= raw.length) return null;
      const hi = hexVal(raw.charCodeAt(i + 1));
      const lo = hexVal(raw.charCodeAt(i + 2));
      if (hi === null || lo === null) return null;
      bytes.push((hi << 4) | lo);
      i += 2;
    } else if (ch < 0x80) {
      bytes.push(ch);
    } else {
      const cp = raw.codePointAt(i);
      const chStr = cp !== undefined ? String.fromCodePoint(cp) : raw[i];
      if (cp !== undefined && cp > 0xffff) i++;
      const encoded = new TextEncoder().encode(chStr);
      for (const b of encoded) bytes.push(b);
    }
  }
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(new Uint8Array(bytes));
  } catch {
    return null;
  }
}

export function resolveOpfHref(opfPath: string, href: string): string {
  // RV-05: opfPath is already percent-decoded from container.xml; do not decode again.
  const dir = opfPath.includes('/') ? opfPath.slice(0, opfPath.lastIndexOf('/')) : '';
  const stripped = href.split('#')[0].split('?')[0];
  const clean = (percentDecodePath(stripped) ?? stripped).replace(/\\/g, '/');
  const combined = dir ? `${dir}/${clean}` : clean;
  const out: string[] = [];
  for (const seg of combined.split('/')) {
    if (!seg || seg === '.') continue;
    if (seg === '..') out.pop();
    else out.push(seg);
  }
  return out.join('/');
}

export function checkedResolveOpfHref(opfPath: string, href: string): string | null {
  const stripped = href.split('#')[0].split('?')[0];
  const clean = percentDecodePath(stripped);
  if (!clean || clean.includes('\0') || clean.includes('\\') || clean.startsWith('/')) {
    return null;
  }
  if (/^[a-zA-Z]:/.test(clean)) return null;
  // RV-05: opfPath is already percent-decoded from container.xml.
  const dir = opfPath.includes('/') ? opfPath.slice(0, opfPath.lastIndexOf('/')) : '';
  const out: string[] = [];
  for (const seg of dir.split('/')) {
    if (!seg || seg === '.') continue;
    if (seg === '..') return null;
    out.push(seg);
  }
  for (const seg of clean.split('/')) {
    if (!seg || seg === '.') continue;
    if (seg === '..') {
      if (out.length === 0) return null;
      out.pop();
    } else {
      out.push(seg);
    }
  }
  if (out.length === 0) return null;
  const resolved = out.join('/');
  return isSafeZipPath(resolved) ? resolved : null;
}

export function mimeForImageName(name: string): string | null {
  const base = name.slice(Math.max(name.lastIndexOf('/'), name.lastIndexOf('\\')) + 1);
  const dot = base.lastIndexOf('.');
  if (dot <= 0) return null;
  const ext = base.slice(dot + 1).toLowerCase();
  switch (ext) {
    case 'jpg':
    case 'jpeg':
      return 'image/jpeg';
    case 'png':
      return 'image/png';
    case 'webp':
      return 'image/webp';
    case 'gif':
      return 'image/gif';
    case 'svg':
    case 'svgz':
      return 'image/svg+xml';
    case 'avif':
      return 'image/avif';
    default:
      return null;
  }
}

const PRECOMPRESSED_EXTS = [
  '.jpg',
  '.jpeg',
  '.png',
  '.webp',
  '.gif',
  '.avif',
  '.mp3',
  '.mp4',
  '.m4a',
  '.m4v',
  '.ogg',
  '.opus',
  '.woff',
  '.woff2',
];

function isPrecompressedMedia(path: string): boolean {
  const lower = path.toLowerCase();
  return PRECOMPRESSED_EXTS.some((ext) => lower.endsWith(ext));
}

function hasValidGzipHeader(bytes: Uint8Array): boolean {
  return bytes.byteLength >= 18 && bytes[0] === 0x1f && bytes[1] === 0x8b && bytes[2] === 0x08;
}

function skipXmlComment(text: string, start: number): number | null {
  const end = text.indexOf('-->', start + 4);
  return end < 0 ? null : end + 3;
}

function skipXmlPi(text: string, start: number): number | null {
  const end = text.indexOf('?>', start + 2);
  return end < 0 ? null : end + 2;
}

export function isSvgRootDocument(text: string): boolean {
  let i = text.startsWith('\uFEFF') ? 1 : 0;
  while (i < text.length) {
    while (i < text.length && /\s/.test(text[i])) i++;
    if (text.startsWith('<!--', i)) {
      const next = skipXmlComment(text, i);
      if (next === null) return false;
      i = next;
    } else if (text.startsWith('<?', i)) {
      const next = skipXmlPi(text, i);
      if (next === null) return false;
      i = next;
    } else if (text.slice(i, i + 9).toUpperCase() === '<!DOCTYPE') {
      let bracketDepth = 0;
      let quote: string | null = null;
      let closed = false;
      i += 9;
      while (i < text.length) {
        const ch = text[i];
        if (quote) {
          if (ch === quote) quote = null;
        } else if (ch === '"' || ch === "'") {
          quote = ch;
        } else if (ch === '[') {
          bracketDepth++;
        } else if (ch === ']' && bracketDepth > 0) {
          bracketDepth--;
        } else if (ch === '>' && bracketDepth === 0) {
          i++;
          closed = true;
          break;
        }
        i++;
      }
      if (!closed) return false;
    } else {
      break;
    }
  }
  if (text.slice(i, i + 4).toLowerCase() !== '<svg') return false;
  const next = text[i + 4];
  return next === undefined || /[\s/>]/.test(next);
}

export function hasExternalDoctype(text: string): boolean {
  let i = 0;
  while (i < text.length) {
    if (text.startsWith('<!--', i)) {
      const next = skipXmlComment(text, i);
      if (next === null) return false;
      i = next;
      continue;
    }
    if (text.startsWith('<?', i)) {
      const next = skipXmlPi(text, i);
      if (next === null) return false;
      i = next;
      continue;
    }
    if (text.slice(i, i + 9).toUpperCase() === '<!DOCTYPE') {
      const headerStart = i + 9;
      let j = headerStart;
      let inQuote: string | null = null;
      while (j < text.length) {
        const ch = text[j];
        if (inQuote) {
          if (ch === inQuote) inQuote = null;
        } else if (ch === '"' || ch === "'") {
          inQuote = ch;
        } else if (ch === '[' || ch === '>') {
          break;
        }
        j++;
      }
      const header = text.slice(headerStart, j).toUpperCase();
      if (/\b(SYSTEM|PUBLIC)\b/.test(header)) return true;
      i = j + 1;
      continue;
    }
    i++;
  }
  return false;
}

export function decodeXmlText(bytes: Uint8Array): string {
  let littleEndian: boolean | null = null;
  if (bytes.byteLength >= 2 && bytes[0] === 0xff && bytes[1] === 0xfe) {
    littleEndian = true;
  } else if (bytes.byteLength >= 2 && bytes[0] === 0xfe && bytes[1] === 0xff) {
    littleEndian = false;
  } else if (
    bytes.byteLength >= 4 &&
    bytes[0] === 0x3c &&
    bytes[1] === 0x00 &&
    bytes[2] === 0x3f &&
    bytes[3] === 0x00
  ) {
    littleEndian = true;
  } else if (
    bytes.byteLength >= 4 &&
    bytes[0] === 0x00 &&
    bytes[1] === 0x3c &&
    bytes[2] === 0x00 &&
    bytes[3] === 0x3f
  ) {
    littleEndian = false;
  }

  if (littleEndian !== null) {
    if (bytes.byteLength % 2 !== 0) {
      throw new Error('Truncated UTF-16 XML data');
    }
    const encoding = littleEndian ? 'utf-16le' : 'utf-16be';
    const text = new TextDecoder(encoding, { fatal: true }).decode(bytes);
    return text.replace(/^\uFEFF/, '');
  }
  const text = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
  return text.replace(/^\uFEFF/, '');
}

export function sniffImageMediaType(bytes: Uint8Array): string | null {
  if (bytes.byteLength >= 8 &&
    bytes[0] === 0x89 && bytes[1] === 0x50 && bytes[2] === 0x4e && bytes[3] === 0x47 &&
    bytes[4] === 0x0d && bytes[5] === 0x0a && bytes[6] === 0x1a && bytes[7] === 0x0a) {
    return 'image/png';
  }
  if (bytes.byteLength >= 3 && bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) {
    return 'image/jpeg';
  }
  if (bytes.byteLength >= 6) {
    const hdr = String.fromCharCode(bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5]);
    if (hdr === 'GIF87a' || hdr === 'GIF89a') return 'image/gif';
  }
  if (bytes.byteLength >= 12) {
    const riff = String.fromCharCode(bytes[0], bytes[1], bytes[2], bytes[3]);
    const webp = String.fromCharCode(bytes[8], bytes[9], bytes[10], bytes[11]);
    if (riff === 'RIFF' && webp === 'WEBP') return 'image/webp';
    const ftyp = String.fromCharCode(bytes[4], bytes[5], bytes[6], bytes[7]);
    const brand = String.fromCharCode(bytes[8], bytes[9], bytes[10], bytes[11]);
    if (ftyp === 'ftyp' && (brand === 'avif' || brand === 'avis')) {
      return 'image/avif';
    }
  }
  try {
    const text = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
    if (isSvgRootDocument(text)) return 'image/svg+xml';
  } catch {
    return null;
  }
  return null;
}

export const MAX_IMAGE_DIMENSION = 16_384;

/**
 * Walks ISOBMFF boxes strictly (`meta` -> `iprp` -> `ipco` -> `ispe`) so
 * literal "ispe" bytes elsewhere cannot spoof AVIF dimensions (AUD-13).
 */
export function avifDimensions(bytes: Uint8Array): { width: number; height: number } | null {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const readBox = (
    start: number,
    endLimit: number,
  ): { type: string; payloadStart: number; payloadEnd: number; next: number } | null => {
    if (start + 8 > endLimit) return null;
    const size32 = view.getUint32(start, false);
    const type = String.fromCharCode(
      bytes[start + 4],
      bytes[start + 5],
      bytes[start + 6],
      bytes[start + 7],
    );
    let headerLen = 8;
    let totalLen = size32;
    if (size32 === 0) {
      totalLen = endLimit - start;
    } else if (size32 === 1) {
      if (start + 16 > endLimit) return null;
      const hi = view.getUint32(start + 8, false);
      const lo = view.getUint32(start + 12, false);
      if (hi > 0) return null; // Beyond 4 GiB exceeds safe in-memory bounds.
      headerLen = 16;
      totalLen = lo;
    }
    if (totalLen < headerLen) return null;
    const next = start + totalLen;
    if (next > endLimit) return null;
    return { type, payloadStart: start + headerLen, payloadEnd: next, next };
  };

  let pos = 0;
  while (pos < bytes.byteLength) {
    const top = readBox(pos, bytes.byteLength);
    if (!top) break;
    if (top.type === 'meta' && top.payloadEnd - top.payloadStart >= 4) {
      // `meta` is a FullBox: skip 4-byte version/flags.
      let mpos = top.payloadStart + 4;
      while (mpos < top.payloadEnd) {
        const metaChild = readBox(mpos, top.payloadEnd);
        if (!metaChild) break;
        if (metaChild.type === 'iprp') {
          let ppos = metaChild.payloadStart;
          while (ppos < metaChild.payloadEnd) {
            const iprpChild = readBox(ppos, metaChild.payloadEnd);
            if (!iprpChild) break;
            if (iprpChild.type === 'ipco') {
              let cpos = iprpChild.payloadStart;
              while (cpos < iprpChild.payloadEnd) {
                const ipcoChild = readBox(cpos, iprpChild.payloadEnd);
                if (!ipcoChild) break;
                if (ipcoChild.type === 'ispe' && ipcoChild.payloadEnd - ipcoChild.payloadStart >= 12) {
                  const width = view.getUint32(ipcoChild.payloadStart + 4, false);
                  const height = view.getUint32(ipcoChild.payloadStart + 8, false);
                  return { width, height };
                }
                cpos = ipcoChild.next;
              }
            }
            ppos = iprpChild.next;
          }
        }
        mpos = metaChild.next;
      }
    }
    pos = top.next;
  }
  return null;
}

export function validateImageBytes(
  fileName: string,
  mediaType: string,
  bytes: Uint8Array,
): string | null {
  if (bytes.byteLength === 0) return `Empty image file: ${fileName}`;
  const lower = fileName.toLowerCase();
  if (mediaType === 'image/svg+xml') {
    if (lower.endsWith('.svgz')) {
      if (!hasValidGzipHeader(bytes)) {
        return `${fileName}: invalid or truncated gzip header for .svgz`;
      }
      return null;
    }
    if (bytes.byteLength >= 2 && bytes[0] === 0x1f && bytes[1] === 0x8b) {
      return `${fileName}: gzipped SVG data must use the .svgz extension`;
    }
    const text = new TextDecoder('utf-8', { fatal: false }).decode(bytes);
    if (!isSvgRootDocument(text)) {
      return `${fileName}: content is not a valid SVG root document`;
    }
    if (/<!ENTITY\b/i.test(text)) {
      return `${fileName}: SVG contains disallowed <!ENTITY declaration`;
    }
    if (hasExternalDoctype(text)) {
      return `${fileName}: SVG contains disallowed external DOCTYPE reference`;
    }
    return null;
  }
  const sniffed = sniffImageMediaType(bytes);
  if (sniffed !== mediaType) {
    return `${fileName}: file signature (${sniffed ?? 'unknown'}) does not match ${mediaType}`;
  }
  if (mediaType === 'image/avif') {
    const dims = avifDimensions(bytes);
    if (!dims) {
      return `${fileName}: invalid or missing AVIF ispe dimensions box`;
    }
    if (
      dims.width < 1 ||
      dims.height < 1 ||
      dims.width > MAX_IMAGE_DIMENSION ||
      dims.height > MAX_IMAGE_DIMENSION
    ) {
      return `${fileName}: AVIF dimensions ${dims.width}×${dims.height} exceed allowed bounds (1–${MAX_IMAGE_DIMENSION})`;
    }
  }
  return null;
}

export function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${bytes} B`;
}

function escapeXml(value: string): string {
  return value
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&apos;');
}

function hasProperty(item: ManifestItem, prop: string): boolean {
  return (item.properties ?? '').split(/\s+/).filter(Boolean).includes(prop);
}

function setProperty(item: ManifestItem, prop: string, enabled: boolean): ManifestItem {
  const tokens = (item.properties ?? '')
    .split(/\s+/)
    .filter((t) => t && t !== prop);
  if (enabled) tokens.push(prop);
  return {
    ...item,
    properties: tokens.length > 0 ? tokens.join(' ') : undefined,
  };
}

export function getActiveCoverId(opf: OpfDocument): string | null {
  const epub3 = opf.manifest.find((i) => hasProperty(i, 'cover-image'));
  if (epub3) return epub3.id;
  const epub2 = opf.metadata.find(
    (m) => m.kind === 'meta' && m.attrs.name === 'cover' && m.attrs.content,
  );
  return epub2?.attrs.content ?? null;
}

export function applyCoverId(
  opf: OpfDocument,
  coverId: string,
  writeEpub2Fallback: boolean,
): OpfDocument {
  let nextUid = opf.nextUid;
  const manifest = opf.manifest.map((item) =>
    setProperty(item, 'cover-image', opf.version === '3.0' && item.id === coverId),
  );
  const metadata = opf.metadata.filter(
    (m) => !(m.kind === 'meta' && m.attrs.name === 'cover'),
  );
  if (opf.version === '2.0' || writeEpub2Fallback) {
    metadata.push({
      uid: nextUid++,
      kind: 'meta',
      name: 'meta',
      value: '',
      attrs: { name: 'cover', content: coverId },
    });
  }
  return { ...opf, manifest, metadata, nextUid };
}

export function clearCoverIfMatches(opf: OpfDocument, id: string): OpfDocument {
  const manifest = opf.manifest.map((item) =>
    item.id === id ? setProperty(item, 'cover-image', false) : item,
  );
  const metadata = opf.metadata.filter(
    (m) =>
      !(m.kind === 'meta' && m.attrs.name === 'cover' && m.attrs.content === id),
  );
  return { ...opf, manifest, metadata };
}

export function getFirstDc(opf: OpfDocument, tag: string): string {
  return opf.metadata.find((m) => m.kind === 'dc' && m.name === tag)?.value ?? '';
}

export function setFirstDc(opf: OpfDocument, tag: string, value: string): OpfDocument {
  const idx = opf.metadata.findIndex((m) => m.kind === 'dc' && m.name === tag);
  if (idx >= 0) {
    const metadata = opf.metadata.map((m, i) => (i === idx ? { ...m, value } : m));
    return { ...opf, metadata };
  }
  return {
    ...opf,
    nextUid: opf.nextUid + 1,
    metadata: [
      ...opf.metadata,
      { uid: opf.nextUid, kind: 'dc', name: tag, value, attrs: {} },
    ],
  };
}

export function getMetaProperty(opf: OpfDocument, prop: string): string {
  return (
    opf.metadata.find((m) => m.kind === 'meta' && m.attrs.property === prop)
      ?.value ?? ''
  );
}

export function setMetaProperty(
  opf: OpfDocument,
  prop: string,
  value: string,
  refines?: string,
): OpfDocument {
  const idx = opf.metadata.findIndex(
    (m) =>
      m.kind === 'meta' &&
      m.attrs.property === prop &&
      (refines === undefined || m.attrs.refines === refines),
  );
  if (idx >= 0) {
    if (!value.trim() && refines !== undefined) {
      return {
        ...opf,
        metadata: opf.metadata.filter((_, i) => i !== idx),
      };
    }
    return {
      ...opf,
      metadata: opf.metadata.map((m, i) => (i === idx ? { ...m, value } : m)),
    };
  }
  if (!value.trim()) return opf;
  const attrs: Record<string, string> = { property: prop };
  if (refines) attrs.refines = refines;
  return {
    ...opf,
    nextUid: opf.nextUid + 1,
    metadata: [
      ...opf.metadata,
      { uid: opf.nextUid, kind: 'meta', name: 'meta', value, attrs },
    ],
  };
}

export function getSeriesInfo(opf: OpfDocument): { name: string; position: string } {
  if (opf.version === '2.0') {
    return {
      name:
        opf.metadata.find(
          (m) => m.kind === 'meta' && m.attrs.name === 'calibre:series',
        )?.attrs.content ?? '',
      position:
        opf.metadata.find(
          (m) => m.kind === 'meta' && m.attrs.name === 'calibre:series_index',
        )?.attrs.content ?? '',
    };
  }
  const col = opf.metadata.find(
    (m) => m.kind === 'meta' && m.attrs.property === 'belongs-to-collection',
  );
  const pos = col?.attrs.id
    ? opf.metadata.find(
        (m) =>
          m.kind === 'meta' &&
          m.attrs.property === 'group-position' &&
          m.attrs.refines === `#${col.attrs.id}`,
      )?.value ?? ''
    : '';
  return { name: col?.value ?? '', position: pos };
}

export function setSeriesInfo(
  opf: OpfDocument,
  name: string,
  position: string,
): OpfDocument {
  let metadata = [...opf.metadata];
  let nextUid = opf.nextUid;

  if (opf.version === '2.0') {
    metadata = metadata.filter(
      (m) =>
        !(
          m.kind === 'meta' &&
          (m.attrs.name === 'calibre:series' ||
            m.attrs.name === 'calibre:series_index')
        ),
    );
    if (name.trim()) {
      metadata.push({
        uid: nextUid++,
        kind: 'meta',
        name: 'meta',
        value: '',
        attrs: { name: 'calibre:series', content: name.trim() },
      });
      if (position.trim()) {
        metadata.push({
          uid: nextUid++,
          kind: 'meta',
          name: 'meta',
          value: '',
          attrs: { name: 'calibre:series_index', content: position.trim() },
        });
      }
    }
    return { ...opf, metadata, nextUid };
  }

  const existing = metadata.find(
    (m) => m.kind === 'meta' && m.attrs.property === 'belongs-to-collection',
  );
  const colId = existing?.attrs.id || 'series-1';
  metadata = metadata.filter(
    (m) =>
      !(
        m.kind === 'meta' &&
        (m.attrs.property === 'belongs-to-collection' ||
          ((m.attrs.property === 'collection-type' ||
            m.attrs.property === 'group-position') &&
            m.attrs.refines === `#${colId}`))
      ),
  );
  if (name.trim()) {
    metadata.push({
      uid: nextUid++,
      kind: 'meta',
      name: 'meta',
      value: name.trim(),
      attrs: { id: colId, property: 'belongs-to-collection' },
    });
    metadata.push({
      uid: nextUid++,
      kind: 'meta',
      name: 'meta',
      value: 'series',
      attrs: { refines: `#${colId}`, property: 'collection-type' },
    });
    if (position.trim()) {
      metadata.push({
        uid: nextUid++,
        kind: 'meta',
        name: 'meta',
        value: position.trim(),
        attrs: { refines: `#${colId}`, property: 'group-position' },
      });
    }
  }
  return { ...opf, metadata, nextUid };
}

export function touchModifiedNow(opf: OpfDocument): OpfDocument {
  const iso = formatUtcIso8601(Math.floor(Date.now() / 1000));
  if (opf.version === '2.0') return opf;
  return setMetaProperty(opf, 'dcterms:modified', iso);
}

function stableAttrsJson(attrs: Record<string, string>): string {
  const sorted: Record<string, string> = {};
  for (const key of Object.keys(attrs).sort()) {
    sorted[key] = attrs[key];
  }
  return JSON.stringify(sorted);
}

function flattenElementText(el: Element): string {
  const chunks: string[] = [];
  const walk = (node: Node) => {
    if (node.nodeType === 3 /* TEXT_NODE */ || node.nodeType === 4 /* CDATA_SECTION_NODE */) {
      const txt = node.nodeValue ?? '';
      if (txt) chunks.push(txt);
    } else if (node.nodeType === 1 /* ELEMENT_NODE */) {
      if (chunks.length > 0 && !/\s$/.test(chunks[chunks.length - 1])) {
        chunks.push(' ');
      }
      for (const child of Array.from(node.childNodes)) {
        walk(child);
      }
    }
  };
  for (const child of Array.from(el.childNodes)) {
    walk(child);
  }
  return chunks.join('').replace(/\s+/g, ' ').trim();
}

export function getNestedFlattenWarnings(opf: OpfDocument): string[] {
  if (!opf.nestedMetaXml) return opf.nestedFlattenWarnings ?? [];
  const out: string[] = [];
  for (const entry of opf.metadata) {
    const saved = opf.nestedMetaXml[entry.uid];
    if (!saved) continue;
    if (entry.value !== saved.value || stableAttrsJson(entry.attrs) !== saved.attrsJson) {
      if (!out.includes(entry.name)) out.push(entry.name);
    }
  }
  return out;
}

export function parseOpfXml(xmlText: string): OpfDocument {
  const parser = new DOMParser();
  const doc = parser.parseFromString(xmlText, 'application/xml');
  const parseErr = doc.querySelector('parsererror');
  if (parseErr) {
    throw new Error(`OPF XML parse error: ${parseErr.textContent?.slice(0, 120) ?? 'Invalid XML'}`);
  }
  const pkg = doc.documentElement;
  if (pkg.localName !== 'package') {
    throw new Error(`Expected <package> root element in OPF, found <${pkg.tagName}>`);
  }
  const packageAttrs: Record<string, string> = {};
  for (const attr of Array.from(pkg.attributes)) {
    packageAttrs[attr.name] = attr.value;
  }
  if (!packageAttrs.xmlns) packageAttrs.xmlns = 'http://www.idpf.org/2007/opf';
  const rawVersion = (packageAttrs.version ?? '3.0').trim();
  let version: EpubVersion;
  if (/^2(\.\d+)?$/.test(rawVersion)) {
    version = '2.0';
  } else if (/^3(\.\d+)?$/.test(rawVersion)) {
    version = '3.0';
  } else {
    throw new Error(`Unsupported OPF version: "${rawVersion}" (expected 2.x or 3.x)`);
  }

  const serializer = new XMLSerializer();
  let metaEl: Element | undefined;
  let manifestEl: Element | undefined;
  let spineEl: Element | undefined;
  let guideEl: Element | undefined;
  const extraSectionsRaw: string[] = [];

  for (const el of Array.from(pkg.children)) {
    if (el.localName === 'metadata' && !metaEl) {
      metaEl = el;
    } else if (el.localName === 'manifest' && !manifestEl) {
      manifestEl = el;
    } else if (el.localName === 'spine' && !spineEl) {
      spineEl = el;
    } else if (el.localName === 'guide' && !guideEl) {
      guideEl = el;
    } else {
      // Preserve unknown and duplicate package-level sections verbatim (AUD-12).
      extraSectionsRaw.push(serializer.serializeToString(el));
    }
  }

  if (!spineEl) {
    throw new Error('OPF is missing required <spine> element');
  }

  const metadataAttrs: Record<string, string> = {};
  const metadata: MetaEntry[] = [];
  const nestedMetaXml: Record<number, NestedMetaXmlEntry> = {};
  let nextUid = 1;
  if (metaEl) {
    for (const attr of Array.from(metaEl.attributes)) {
      metadataAttrs[attr.name] = attr.value;
    }
    for (const child of Array.from(metaEl.children)) {
      const attrs: Record<string, string> = {};
      for (const attr of Array.from(child.attributes)) {
        attrs[attr.name] = attr.value;
      }
      const kind: MetaKind =
        child.localName === 'meta'
          ? 'meta'
          : child.localName === 'link'
            ? 'link'
            : child.tagName.startsWith('dc:')
              ? 'dc'
              : 'other';
      const uid = nextUid++;
      const hasNested = child.children.length > 0;
      // NO2-10: metadata values preserved verbatim, not trimmed —
      // except CR/LF at the edges (pretty-printing/line endings).
      const value = (hasNested ? flattenElementText(child) : (child.textContent ?? '')).replace(
        /^[\r\n]+|[\r\n]+$/g,
        '',
      );
      if (hasNested) {
        nestedMetaXml[uid] = {
          value,
          attrsJson: stableAttrsJson(attrs),
          rawXml: serializer.serializeToString(child),
        };
      }
      metadata.push({
        uid,
        kind,
        name: child.tagName,
        value,
        attrs,
      });
    }
  }
  if (!metadataAttrs['xmlns:dc']) {
    metadataAttrs['xmlns:dc'] = 'http://purl.org/dc/elements/1.1/';
  }

  const manifestAttrs: Record<string, string> = {};
  if (manifestEl) {
    for (const attr of Array.from(manifestEl.attributes)) {
      manifestAttrs[attr.name] = attr.value;
    }
  }
  const manifest: ManifestItem[] = [];
  if (manifestEl) {
    for (const item of Array.from(manifestEl.children)) {
      if (item.localName !== 'item') continue;
      const extraAttrs: Record<string, string> = {};
      for (const attr of Array.from(item.attributes)) {
        if (
          attr.name === 'id' ||
          attr.name === 'href' ||
          attr.name === 'media-type' ||
          attr.name === 'properties'
        ) {
          continue;
        }
        extraAttrs[attr.name] = attr.value;
      }
      manifest.push({
        id: item.getAttribute('id') ?? '',
        href: item.getAttribute('href') ?? '',
        mediaType: item.getAttribute('media-type') ?? '',
        properties: item.getAttribute('properties') ?? undefined,
        extraAttrs: Object.keys(extraAttrs).length > 0 ? extraAttrs : undefined,
      });
    }
  }

  return {
    version,
    packageAttrs,
    metadataAttrs,
    manifestAttrs: Object.keys(manifestAttrs).length > 0 ? manifestAttrs : undefined,
    metadata,
    manifest,
    spineRaw: serializer.serializeToString(spineEl),
    guideRaw: guideEl ? serializer.serializeToString(guideEl) : null,
    extraSectionsRaw: extraSectionsRaw.length > 0 ? extraSectionsRaw : undefined,
    nestedMetaXml: Object.keys(nestedMetaXml).length > 0 ? nestedMetaXml : undefined,
    nextUid,
  };
}

export function serializeOpfXml(opf: OpfDocument): string {
  const pkgAttrs = Object.entries(opf.packageAttrs)
    .map(([k, v]) => `${k}="${escapeXml(v)}"`)
    .join(' ');
  const metaAttrs = Object.entries(opf.metadataAttrs)
    .map(([k, v]) => `${k}="${escapeXml(v)}"`)
    .join(' ');

  const metaLines = opf.metadata.map((entry) => {
    const savedNested = opf.nestedMetaXml?.[entry.uid];
    if (
      savedNested &&
      entry.value === savedNested.value &&
      stableAttrsJson(entry.attrs) === savedNested.attrsJson
    ) {
      return `    ${savedNested.rawXml}`;
    }
    const attrStr = Object.entries(entry.attrs)
      .filter(([, v]) => v !== undefined)
      .map(([k, v]) => ` ${k}="${escapeXml(v)}"`)
      .join('');
    if ((entry.kind === 'meta' || entry.kind === 'link') && !entry.value) {
      return `    <${entry.name}${attrStr}/>`;
    }
    return `    <${entry.name}${attrStr}>${escapeXml(entry.value)}</${entry.name}>`;
  });

  const manifestLines = opf.manifest.map((item) => {
    const props = item.properties ? ` properties="${escapeXml(item.properties)}"` : '';
    const extraStr = item.extraAttrs
      ? Object.entries(item.extraAttrs)
          .filter(([k]) => k !== 'id' && k !== 'href' && k !== 'media-type' && k !== 'properties')
          .map(([k, v]) => ` ${k}="${escapeXml(v)}"`)
          .join('')
      : '';
    return `    <item id="${escapeXml(item.id)}" href="${escapeXml(item.href)}" media-type="${escapeXml(item.mediaType)}"${props}${extraStr}/>`;
  });

  const parts = [
    '<?xml version="1.0" encoding="utf-8"?>',
    `<package ${pkgAttrs}>`,
    `  <metadata ${metaAttrs}>`,
    ...metaLines,
    '  </metadata>',
    opf.manifestAttrs && Object.keys(opf.manifestAttrs).length > 0
      ? `  <manifest ${Object.entries(opf.manifestAttrs)
          .map(([k, v]) => `${k}="${escapeXml(v)}"`)
          .join(' ')}>`
      : '  <manifest>',
    ...manifestLines,
    '  </manifest>',
    `  ${opf.spineRaw}`,
  ];
  if (opf.guideRaw) parts.push(`  ${opf.guideRaw}`);
  if (opf.extraSectionsRaw) {
    for (const section of opf.extraSectionsRaw) {
      parts.push(`  ${section}`);
    }
  }
  parts.push('</package>');
  return parts.join('\n');
}

/** Unix seconds -> UTC ISO-8601, mirroring Rust format_utc_iso8601 (NO2-12/16). */
export function formatUtcIso8601(unixSecs: number): string {
  const d = new Date(unixSecs * 1000);
  const pad = (n: number, w = 2) => String(n).padStart(w, '0');
  return `${pad(d.getUTCFullYear(), 4)}-${pad(d.getUTCMonth() + 1)}-${pad(d.getUTCDate())}T${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}:${pad(d.getUTCSeconds())}Z`;
}

export const MAX_ARCHIVE_ENTRIES = 10_000;
export const MAX_ENTRY_UNCOMPRESSED_BYTES = 64 * 1024 * 1024;
export const MAX_TOTAL_UNCOMPRESSED_BYTES = 256 * 1024 * 1024;
const MIMETYPE_TEXT = 'application/epub+zip';
const MAX_MIMETYPE_BYTES = 1024;

interface ZipStreamHelper {
  on(event: 'data', cb: (chunk: Uint8Array) => void): ZipStreamHelper;
  on(event: 'end', cb: () => void): ZipStreamHelper;
  on(event: 'error', cb: (err: unknown) => void): ZipStreamHelper;
  pause(): ZipStreamHelper;
  resume(): ZipStreamHelper;
}

interface StreamableZipEntry {
  internalStream?: (type: 'uint8array') => ZipStreamHelper;
  async(type: 'uint8array'): Promise<Uint8Array>;
}

async function readZipEntryBounded(
  entry: JSZip.JSZipObject,
  maxBytes: number,
  tooLargeMessage: () => string,
): Promise<Uint8Array> {
  const streamable = entry as unknown as StreamableZipEntry;
  if (typeof streamable.internalStream !== 'function') {
    const bytes = await streamable.async('uint8array');
    if (bytes.byteLength > maxBytes) {
      throw new Error(tooLargeMessage());
    }
    return bytes;
  }

  return new Promise<Uint8Array>((resolve, reject) => {
    const stream = streamable.internalStream!('uint8array');
    let chunks: Uint8Array[] = [];
    let total = 0;
    let settled = false;

    const fail = (err: unknown) => {
      if (settled) return;
      settled = true;
      chunks = [];
      try {
        stream.pause();
      } catch {
        // ignore pause errors during abort
      }
      reject(err instanceof Error ? err : new Error(String(err)));
    };

    stream
      .on('data', (chunk: Uint8Array) => {
        if (settled) return;
        total += chunk.byteLength;
        if (total > maxBytes) {
          fail(new Error(tooLargeMessage()));
          return;
        }
        chunks.push(chunk);
      })
      .on('error', (err: unknown) => fail(err))
      .on('end', () => {
        if (settled) return;
        settled = true;
        const out = new Uint8Array(total);
        let offset = 0;
        for (const c of chunks) {
          out.set(c, offset);
          offset += c.byteLength;
        }
        chunks = [];
        resolve(out);
      })
      .resume();
  });
}

export async function openEpubFile(file: File): Promise<EpubBook> {
  if (file.size > MAX_TOTAL_UNCOMPRESSED_BYTES) {
    throw new Error(
      `EPUB archive exceeds maximum allowed size (${MAX_TOTAL_UNCOMPRESSED_BYTES} bytes)`,
    );
  }
  const buffer = await file.arrayBuffer();
  const zip = await JSZip.loadAsync(buffer);
  const entries = new Map<string, Uint8Array>();

  const names = Object.keys(zip.files);
  if (names.length > MAX_ARCHIVE_ENTRIES) {
    throw new Error(
      `EPUB archive contains too many entries (${names.length}, max ${MAX_ARCHIVE_ENTRIES})`,
    );
  }
  let totalBytes = 0;
  let sawMimetype = false;
  const seenLower = new Set<string>();
  for (const name of names) {
    const entry = zip.files[name];
    if (entry.dir) continue;
    if (!isSafeZipPath(name)) {
      throw new Error(`Rejected unsafe ZIP entry path: ${name}`);
    }
    const lower = name.toLowerCase();
    if (lower === 'mimetype') {
      if (name !== 'mimetype') {
        throw new Error(`Rejected non-canonical mimetype entry path: ${name}`);
      }
      if (sawMimetype) {
        throw new Error('Rejected duplicate mimetype entry in EPUB archive');
      }
      sawMimetype = true;
      const mimeBytes = await readZipEntryBounded(
        entry,
        MAX_MIMETYPE_BYTES,
        () => 'Invalid EPUB mimetype entry (oversized)',
      );
      const mimeText = new TextDecoder('ascii', { fatal: false }).decode(mimeBytes).trim();
      if (mimeText !== MIMETYPE_TEXT) {
        throw new Error(`Invalid EPUB mimetype entry: expected "${MIMETYPE_TEXT}"`);
      }
      continue;
    }
    if (seenLower.has(lower)) {
      throw new Error(`Rejected case-colliding ZIP entry path: ${name}`);
    }
    seenLower.add(lower);
    // Pre-check header metadata when available, and enforce stream budget
    // chunk-by-chunk while inflating (REV-06).
    const declaredSize = (entry as unknown as { _data?: { uncompressedSize?: number } })
      ._data?.uncompressedSize;
    if (
      typeof declaredSize === 'number' &&
      declaredSize > MAX_ENTRY_UNCOMPRESSED_BYTES
    ) {
      throw new Error(
        `ZIP entry "${name}" exceeds maximum allowed uncompressed size (${MAX_ENTRY_UNCOMPRESSED_BYTES} bytes)`,
      );
    }
    const remainingTotal = MAX_TOTAL_UNCOMPRESSED_BYTES - totalBytes;
    const entryMax = Math.min(MAX_ENTRY_UNCOMPRESSED_BYTES, remainingTotal);
    const bytes = await readZipEntryBounded(entry, entryMax, () =>
      totalBytes + entryMax >= MAX_TOTAL_UNCOMPRESSED_BYTES &&
      remainingTotal < MAX_ENTRY_UNCOMPRESSED_BYTES
        ? `EPUB archive exceeds maximum allowed total uncompressed size (${MAX_TOTAL_UNCOMPRESSED_BYTES} bytes)`
        : `ZIP entry "${name}" exceeds maximum allowed uncompressed size (${MAX_ENTRY_UNCOMPRESSED_BYTES} bytes)`,
    );
    totalBytes += bytes.byteLength;
    if (totalBytes > MAX_TOTAL_UNCOMPRESSED_BYTES) {
      throw new Error(
        `EPUB archive exceeds maximum allowed total uncompressed size (${MAX_TOTAL_UNCOMPRESSED_BYTES} bytes)`,
      );
    }
    entries.set(name, bytes);
  }

  const containerBytes = entries.get('META-INF/container.xml');
  if (!containerBytes) {
    throw new Error('EPUB archive is missing META-INF/container.xml');
  }
  const containerXml = decodeXmlText(containerBytes);
  const containerDoc = new DOMParser().parseFromString(containerXml, 'application/xml');
  const containerErr = containerDoc.querySelector('parsererror');
  if (containerErr) {
    throw new Error(
      `Malformed META-INF/container.xml: ${containerErr.textContent?.slice(0, 120) ?? 'Invalid XML'}`,
    );
  }
  const rootfiles = Array.from(containerDoc.getElementsByTagNameNS('*', 'rootfile')).filter((el) =>
    Boolean(el.getAttribute('full-path')?.trim()),
  );
  const rootfile =
    rootfiles.find(
      (el) => el.getAttribute('media-type')?.trim().toLowerCase() === 'application/oebps-package+xml',
    ) ?? rootfiles[0];
  const rawOpfPath = rootfile?.getAttribute('full-path')?.trim();
  const opfPath = rawOpfPath ? percentDecodePath(rawOpfPath) : null;
  if (!opfPath || !isSafeZipPath(opfPath)) {
    throw new Error('Invalid or missing OPF rootfile path in container.xml');
  }
  const opfBytes = entries.get(opfPath);
  if (!opfBytes) {
    throw new Error(`OPF rootfile "${opfPath}" not found in archive`);
  }
  const opf = parseOpfXml(decodeXmlText(opfBytes));
  for (const item of opf.manifest) {
    const href = item.href.trim();
    if (href.includes('://') || href.startsWith('data:') || href.startsWith('#')) {
      continue;
    }
    if (!checkedResolveOpfHref(opfPath, href)) {
      throw new Error(`Unsafe manifest href "${item.href}" in OPF "${opfPath}"`);
    }
  }

  return {
    fileName: file.name,
    originalSizeBytes: file.size,
    opfPath,
    opf,
    entries,
    dirty: false,
    protection: detectProtection(entries),
    originalIdentifier: uniqueIdentifierValue(opf),
  };
}

export function nextUniqueImageLocation(
  opfPath: string,
  opf: OpfDocument,
  entries: Map<string, Uint8Array>,
  rawName: string,
): { href: string; archivePath: string } {
  const sanitized = rawName.replace(/[^a-zA-Z0-9._-]/g, '_');
  const dot = sanitized.lastIndexOf('.');
  const rawStem = dot >= 0 ? sanitized.slice(0, dot) : sanitized;
  const rawExt = dot >= 0 ? sanitized.slice(dot + 1).toLowerCase() : 'png';
  const stem = rawStem.replace(/^_+|_+$/g, '') ? rawStem : 'image';
  const ext = rawExt || 'png';
  const existingImg = opf.manifest.find((i) => i.mediaType.startsWith('image/'));
  const dir = existingImg?.href.includes('/')
    ? existingImg.href.slice(0, existingImg.href.lastIndexOf('/'))
    : 'images';

  const existingLower = new Set(Array.from(entries.keys(), (k) => k.toLowerCase()));
  let attempt = 0;
  while (true) {
    const fname = attempt === 0 ? `${stem}.${ext}` : `${stem}-${attempt}.${ext}`;
    const href = dir ? `${dir}/${fname}` : fname;
    const archivePath = resolveOpfHref(opfPath, href);
    if (!existingLower.has(archivePath.toLowerCase())) return { href, archivePath };
    attempt++;
  }
}

export function nextUniqueManifestId(opf: OpfDocument, rawName: string): string {
  const sanitized = rawName.replace(/\.[^.]+$/, '').replace(/[^a-zA-Z0-9_-]/g, '_');
  const base = sanitized.replace(/^_+|_+$/g, '') ? sanitized : 'image';
  const prefix = /^[a-zA-Z]/.test(base) ? base : `img_${base}`;
  let attempt = 0;
  while (true) {
    const candidate = attempt === 0 ? prefix : `${prefix}_${attempt}`;
    if (!opf.manifest.some((i) => i.id === candidate)) return candidate;
    attempt++;
  }
}

export async function measureImageSize(
  bytes: Uint8Array,
  mediaType: string,
): Promise<{ width?: number; height?: number; objectUrl: string }> {
  const safeBytes = new Uint8Array(bytes.byteLength);
  safeBytes.set(bytes);
  const blob = new Blob([safeBytes.buffer], { type: mediaType });
  const objectUrl = URL.createObjectURL(blob);
  return new Promise((resolve) => {
    const img = new Image();
    img.onload = () => {
      if (img.naturalWidth > MAX_IMAGE_DIMENSION || img.naturalHeight > MAX_IMAGE_DIMENSION) {
        resolve({ objectUrl });
        return;
      }
      resolve({ width: img.naturalWidth, height: img.naturalHeight, objectUrl });
    };
    img.onerror = () => resolve({ objectUrl });
    img.src = objectUrl;
  });
}

export function isReferencingDoc(path: string): boolean {
  const lower = path.toLowerCase();
  return (
    lower.endsWith('.xhtml') ||
    lower.endsWith('.html') ||
    lower.endsWith('.htm') ||
    lower.endsWith('.css') ||
    lower.endsWith('.ncx') ||
    lower.endsWith('.svg')
  );
}

function isValidXmlCodePoint(cp: number): boolean {
  return Number.isInteger(cp) && cp >= 0 && cp <= 0x10ffff && !(cp >= 0xd800 && cp <= 0xdfff);
}

export function unescapeXmlRefValue(raw: string): string {
  if (!raw.includes('&')) return raw;
  return raw.replace(/&(#x[0-9a-fA-F]+|#\d+|amp|lt|gt|quot|apos);/g, (m, ent: string) => {
    switch (ent) {
      case 'amp':
        return '&';
      case 'lt':
        return '<';
      case 'gt':
        return '>';
      case 'quot':
        return '"';
      case 'apos':
        return "'";
      default:
        if (ent.startsWith('#x')) {
          const cp = Number.parseInt(ent.slice(2), 16);
          return isValidXmlCodePoint(cp) ? String.fromCodePoint(cp) : m;
        }
        if (ent.startsWith('#')) {
          const cp = Number.parseInt(ent.slice(1), 10);
          return isValidXmlCodePoint(cp) ? String.fromCodePoint(cp) : m;
        }
        return m;
    }
  });
}

function pushResolvedRef(out: Set<string>, basePath: string, rawRef: string): void {
  const trimmed = rawRef.trim();
  if (!trimmed || trimmed.startsWith('#') || trimmed.startsWith('data:') || trimmed.includes('://')) {
    return;
  }
  out.add(resolveOpfHref(basePath, trimmed));
}

function scanCssUrls(out: Set<string>, basePath: string, css: string): void {
  let i = 0;
  while (i < css.length) {
    if (css[i] === '/' && css[i + 1] === '*') {
      const end = css.indexOf('*/', i + 2);
      if (end < 0) return;
      i = end + 2;
      continue;
    }
    if (css[i] === '"' || css[i] === "'") {
      const quote = css[i++];
      while (i < css.length) {
        if (css[i] === '\\' && i + 1 < css.length) {
          i += 2;
          continue;
        }
        if (css[i] === quote) {
          i++;
          break;
        }
        i++;
      }
      continue;
    }
    if (
      css.slice(i, i + 4).toLowerCase() === 'url(' &&
      (i === 0 || !/[a-zA-Z0-9_-]/.test(css[i - 1]))
    ) {
      i += 4;
      while (i < css.length && /\s/.test(css[i])) i++;
      let value = '';
      if (css[i] === '"' || css[i] === "'") {
        const quote = css[i++];
        let buf = '';
        while (i < css.length) {
          if (css[i] === '\\' && i + 1 < css.length) {
            buf += css[i + 1];
            i += 2;
            continue;
          }
          if (css[i] === quote) {
            i++;
            break;
          }
          buf += css[i++];
        }
        value = buf;
        while (i < css.length && css[i] !== ')') i++;
        if (i < css.length) i++;
      } else {
        let buf = '';
        while (i < css.length) {
          if (css[i] === '\\' && i + 1 < css.length) {
            buf += css[i + 1];
            i += 2;
            continue;
          }
          if (css[i] === ')') {
            i++;
            break;
          }
          buf += css[i++];
        }
        value = buf.trim();
      }
      pushResolvedRef(out, basePath, value);
      continue;
    }
    i++;
  }
}

function scanTagAttributes(out: Set<string>, basePath: string, tagBody: string): void {
  let i = 0;
  while (i < tagBody.length && !/[\s/>]/.test(tagBody[i])) i++;
  while (i < tagBody.length) {
    while (i < tagBody.length && /[\s/]/.test(tagBody[i])) i++;
    const nameStart = i;
    while (i < tagBody.length && !/[\s=/>]/.test(tagBody[i])) i++;
    const name = tagBody.slice(nameStart, i).toLowerCase();
    while (i < tagBody.length && /\s/.test(tagBody[i])) i++;
    if (tagBody[i] !== '=') continue;
    i++;
    while (i < tagBody.length && /\s/.test(tagBody[i])) i++;
    let value = '';
    if (tagBody[i] === '"' || tagBody[i] === "'") {
      const quote = tagBody[i++];
      const start = i;
      while (i < tagBody.length && tagBody[i] !== quote) i++;
      value = tagBody.slice(start, i);
      if (i < tagBody.length) i++;
    } else {
      const start = i;
      while (i < tagBody.length && !/[\s/>]/.test(tagBody[i])) i++;
      value = tagBody.slice(start, i);
    }
    if (!name) continue;
    const unescaped = unescapeXmlRefValue(value);
    if (name === 'href' || name === 'xlink:href' || name === 'src') {
      pushResolvedRef(out, basePath, unescaped);
    } else if (name === 'style') {
      scanCssUrls(out, basePath, unescaped);
    }
  }
}

export function extractDocumentReferences(docPath: string, text: string): Set<string> {
  const out = new Set<string>();
  if (docPath.toLowerCase().endsWith('.css')) {
    scanCssUrls(out, docPath, text);
    return out;
  }
  let i = 0;
  while (i < text.length) {
    const lt = text.indexOf('<', i);
    if (lt < 0) break;
    if (text.startsWith('<!--', lt)) {
      const end = text.indexOf('-->', lt + 4);
      if (end < 0) break;
      i = end + 3;
      continue;
    }
    if (text.startsWith('<![CDATA[', lt)) {
      const end = text.indexOf(']]>', lt + 9);
      if (end < 0) break;
      i = end + 3;
      continue;
    }
    if (text.startsWith('<?', lt)) {
      const end = text.indexOf('?>', lt + 2);
      if (end < 0) break;
      i = end + 2;
      continue;
    }
    if (text.startsWith('<!', lt)) {
      // Skip declarations respecting quotes and nested [...] internal subsets (AUD-16b).
      let d = lt + 2;
      let bracketDepth = 0;
      let declQuote: string | null = null;
      while (d < text.length) {
        const ch = text[d];
        if (declQuote) {
          if (ch === declQuote) declQuote = null;
        } else if (ch === '"' || ch === "'") {
          declQuote = ch;
        } else if (ch === '[') {
          bracketDepth++;
        } else if (ch === ']' && bracketDepth > 0) {
          bracketDepth--;
        } else if (ch === '>' && bracketDepth === 0) {
          break;
        }
        d++;
      }
      if (d >= text.length) break;
      i = d + 1;
      continue;
    }
    let j = lt + 1;
    let inQuote: string | null = null;
    while (j < text.length) {
      const ch = text[j];
      if (inQuote) {
        if (ch === inQuote) inQuote = null;
      } else if (ch === '"' || ch === "'") {
        inQuote = ch;
      } else if (ch === '>') {
        break;
      }
      j++;
    }
    if (j >= text.length) break;
    const tagBody = text.slice(lt + 1, j);
    if (!tagBody.startsWith('/')) {
      scanTagAttributes(out, docPath, tagBody);
      if (/^style([\s/>]|$)/i.test(tagBody) && !tagBody.trimEnd().endsWith('/')) {
        const closeMatch = text.slice(j + 1).search(/<\/style\s*>/i);
        if (closeMatch >= 0) {
          scanCssUrls(out, docPath, unescapeXmlRefValue(text.slice(j + 1, j + 1 + closeMatch)));
          i = j + 1 + closeMatch;
          continue;
        }
      }
    }
    i = j + 1;
  }
  return out;
}

function countDocRefs(refSets: Set<string>[], archivePath: string): number {
  let count = 0;
  for (const refs of refSets) {
    if (refs.has(archivePath)) count++;
  }
  return count;
}

export async function buildImageInventory(book: EpubBook): Promise<ImageAsset[]> {
  const coverId = getActiveCoverId(book.opf);
  const decoder = new TextDecoder();
  const refSets: Set<string>[] = [];
  for (const [p, bytes] of book.entries) {
    if (isReferencingDoc(p)) {
      refSets.push(extractDocumentReferences(p, decoder.decode(bytes)));
    }
  }

  const seen = new Set<string>();
  const pending: Array<{
    id: string;
    href: string;
    archivePath: string;
    mediaType: string;
    bytes: Uint8Array;
    isCover: boolean;
    isOrphan: boolean;
  }> = [];

  for (const item of book.opf.manifest) {
    if (!item.mediaType.toLowerCase().startsWith('image/')) continue;
    const archivePath = resolveOpfHref(book.opfPath, item.href);
    seen.add(archivePath);
    pending.push({
      id: item.id,
      href: item.href,
      archivePath,
      mediaType: item.mediaType,
      bytes: book.entries.get(archivePath) ?? new Uint8Array(),
      isCover: coverId === item.id,
      isOrphan: false,
    });
  }

  for (const [path, bytes] of book.entries) {
    if (seen.has(path)) continue;
    const mime = mimeForImageName(path);
    if (!mime) continue;
    pending.push({
      id: '(orphan)',
      href: path,
      archivePath: path,
      mediaType: mime,
      bytes,
      isCover: false,
      isOrphan: true,
    });
  }

  const assets = await Promise.all(
    pending.map(async (entry): Promise<ImageAsset> => {
      const { width, height, objectUrl } = await measureImageSize(entry.bytes, entry.mediaType);
      return {
        id: entry.id,
        href: entry.href,
        archivePath: entry.archivePath,
        mediaType: entry.mediaType,
        sizeBytes: entry.bytes.length,
        width,
        height,
        isCover: entry.isCover,
        isOrphan: entry.isOrphan,
        xhtmlRefs: countDocRefs(refSets, entry.archivePath),
        objectUrl,
      };
    }),
  );

  assets.sort((a, b) => Number(b.isCover) - Number(a.isCover) || a.archivePath.localeCompare(b.archivePath));
  return assets;
}

export interface ValidationMessage {
  field: string;
  message: string;
  /** Set when package unique-identifier matches no metadata id (fixable). */
  danglingUniqueId?: string;
}

export function validateOpf(
  book: EpubBook,
  tr: Translations = getTranslations('en'),
): ValidationMessage[] {
  const issues: ValidationMessage[] = [];
  for (const tag of ['dc:identifier', 'dc:title', 'dc:language']) {
    const val = getFirstDc(book.opf, tag);
    if (!val.trim()) {
      issues.push({
        field: tag,
        message: fillTemplate(tr.validation_missing_field, { field: tag }),
      });
    }
  }
  const uniqueId = book.opf.packageAttrs['unique-identifier'];
  if (uniqueId && !book.opf.metadata.some((m) => m.attrs.id === uniqueId)) {
    issues.push({
      field: 'dc:identifier',
      message: fillTemplate(tr.validation_dangling_unique_id, { uid: uniqueId }),
      danglingUniqueId: uniqueId,
    });
  }
  for (const entry of book.opf.metadata) {
    if (
      entry.kind === 'dc' &&
      !entry.value.trim() &&
      entry.name !== 'dc:identifier' &&
      entry.name !== 'dc:title' &&
      entry.name !== 'dc:language'
    ) {
      issues.push({
        field: entry.name,
        message: fillTemplate(tr.validation_empty_field, { field: entry.name }),
      });
    }
  }
  const seenIds = new Set<string>();
  for (const item of book.opf.manifest) {
    if (!item.id || !item.href.trim()) {
      issues.push({ field: 'manifest', message: 'Manifest item has empty id or href' });
      continue;
    }
    if (seenIds.has(item.id)) {
      issues.push({
        field: 'manifest',
        message: fillTemplate(tr.validation_duplicate_id, { id: item.id }),
      });
    }
    seenIds.add(item.id);
    const href = item.href.trim();
    if (href.includes('://') || href.startsWith('data:') || href.startsWith('#')) continue;
    const resolved = checkedResolveOpfHref(book.opfPath, href);
    if (!resolved || !book.entries.has(resolved)) {
      issues.push({
        field: 'manifest',
        message: fillTemplate(tr.validation_missing_file, { path: item.href }),
      });
    }
  }
  const coverId = getActiveCoverId(book.opf);
  if (coverId && !book.opf.manifest.some((i) => i.id === coverId)) {
    issues.push({
      field: 'cover',
      message: fillTemplate(tr.validation_dangling_cover, { id: coverId }),
    });
  }
  return issues;
}

function percentEncodeSegment(segment: string): string {
  const bytes = new TextEncoder().encode(segment);
  let out = '';
  for (const b of bytes) {
    const keep =
      (b >= 0x41 && b <= 0x5a) ||
      (b >= 0x61 && b <= 0x7a) ||
      (b >= 0x30 && b <= 0x39) ||
      b === 0x2d ||
      b === 0x5f ||
      b === 0x2e ||
      b === 0x7e;
    out += keep ? String.fromCharCode(b) : `%${b.toString(16).toUpperCase().padStart(2, '0')}`;
  }
  return out;
}

export function relativeHrefFromOpf(opfPath: string, archivePath: string): string {
  const opfDir = opfPath.includes('/')
    ? opfPath.slice(0, opfPath.lastIndexOf('/')).split('/').filter(Boolean)
    : [];
  const target = archivePath.split('/').filter(Boolean);
  let common = 0;
  while (common < opfDir.length && common < target.length && opfDir[common] === target[common]) {
    common++;
  }
  const up = Array.from({ length: opfDir.length - common }, () => '..');
  const tail = target.slice(common).map((seg) => percentEncodeSegment(seg));
  return [...up, ...tail].join('/');
}

export function promoteOrphanImage(
  book: EpubBook,
  archivePath: string,
  makeCover: boolean,
  writeEpub2Fallback: boolean,
): { book: EpubBook; id: string } {
  const existing = book.opf.manifest.find(
    (i) => resolveOpfHref(book.opfPath, i.href) === archivePath,
  );
  if (existing) {
    const nextOpf = makeCover
      ? applyCoverId(book.opf, existing.id, writeEpub2Fallback)
      : book.opf;
    return {
      book: makeCover ? { ...book, opf: nextOpf, dirty: true } : book,
      id: existing.id,
    };
  }
  const mediaType = mimeForImageName(archivePath) ?? 'image/png';
  const entryBytes = book.entries.get(archivePath);
  if (!entryBytes) {
    throw new Error(`Missing archive entry bytes for image: ${archivePath}`);
  }
  const validationError = validateImageBytes(archivePath, mediaType, entryBytes);
  if (validationError) {
    throw new Error(validationError);
  }
  const fileName = archivePath.split('/').pop() ?? archivePath;
  const id = nextUniqueManifestId(book.opf, fileName);
  const href = relativeHrefFromOpf(book.opfPath, archivePath);
  let nextOpf: OpfDocument = {
    ...book.opf,
    manifest: [...book.opf.manifest, { id, href, mediaType }],
  };
  if (makeCover) {
    nextOpf = applyCoverId(nextOpf, id, writeEpub2Fallback);
  }
  return {
    book: { ...book, opf: nextOpf, dirty: true },
    id,
  };
}

/**
 * Exports an OCF-compliant EPUB with `mimetype` stored first and all other files
 * compressed with DEFLATE level 9 (maximum compression).
 */
export async function exportMaxCompressedEpub(
  book: EpubBook,
  targetFileName: string,
  prefs: Prefs,
  onProgress?: (percent: number) => void,
): Promise<SaveResult> {
  // NO2-02: refuse exports that could corrupt a protected book.
  if (protectionBlocksSave(book.protection)) {
    throw new Error(
      'Protected book (DRM/encryption): export refused to avoid corruption',
    );
  }
  if (
    book.protection &&
    book.protection.obfuscatedFonts.length > 0 &&
    uniqueIdentifierValue(book.opf) !== (book.originalIdentifier ?? null)
  ) {
    throw new Error(
      'Protected book (obfuscated fonts): identifier change refused to avoid corruption',
    );
  }
  const opf = prefs.autoUpdateModified ? touchModifiedNow(book.opf) : book.opf;
  const opfXml = serializeOpfXml(opf);
  const encoder = new TextEncoder();

  const entries = new Map(book.entries);
  entries.set(book.opfPath, encoder.encode(opfXml));

  const zip = new JSZip();
  zip.file('mimetype', 'application/epub+zip', { compression: 'STORE' });

  let entryCount = 1;
  let totalBytes = MIMETYPE_TEXT.length;
  const seenLower = new Set<string>();
  for (const [path, bytes] of entries) {
    if (path === 'mimetype') continue;
    if (entryCount + 1 > MAX_ARCHIVE_ENTRIES) {
      throw new Error(
        `Refusing to write EPUB with more than ${MAX_ARCHIVE_ENTRIES} archive entries`,
      );
    }
    if (bytes.byteLength > MAX_ENTRY_UNCOMPRESSED_BYTES) {
      throw new Error(
        `ZIP entry '${path}' exceeds maximum allowed uncompressed size (${MAX_ENTRY_UNCOMPRESSED_BYTES} bytes)`,
      );
    }
    totalBytes += bytes.byteLength;
    if (totalBytes > MAX_TOTAL_UNCOMPRESSED_BYTES) {
      throw new Error(
        `EPUB archive exceeds maximum allowed uncompressed size (${MAX_TOTAL_UNCOMPRESSED_BYTES} bytes)`,
      );
    }
    if (path.toLowerCase() === 'mimetype') {
      throw new Error(`Refusing to write non-canonical mimetype entry path: ${path}`);
    }
    if (!isSafeZipPath(path)) {
      throw new Error(`Refusing to write unsafe archive path: ${path}`);
    }
    const lower = path.toLowerCase();
    if (seenLower.has(lower)) {
      throw new Error(`Refusing to write case-colliding archive path: ${path}`);
    }
    seenLower.add(lower);
    zip.file(
      path,
      bytes,
      isPrecompressedMedia(path)
        ? { compression: 'STORE' }
        : { compression: 'DEFLATE', compressionOptions: { level: 9 } },
    );
    entryCount++;
  }

  onProgress?.(0);
  const blob = await zip.generateAsync(
    {
      type: 'blob',
      mimeType: 'application/epub+zip',
      compression: 'DEFLATE',
      compressionOptions: { level: 9 },
    },
    (meta) => {
      onProgress?.(Math.min(100, Math.max(0, Math.round(meta.percent))));
    },
  );
  onProgress?.(100);

  const savedBytes = blob.size;
  const originalBytes = book.originalSizeBytes;
  const savingsPct =
    originalBytes > 0 ? ((originalBytes - savedBytes) / originalBytes) * 100 : 0;

  return {
    blob,
    fileName: targetFileName,
    originalBytes,
    savedBytes,
    savingsPct,
    entryCount,
    opf,
  };
}

async function fetchBytes(url: string): Promise<Uint8Array> {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`Failed to fetch sample asset: ${url}`);
  return new Uint8Array(await res.arrayBuffer());
}

/** Creates an authentic sample EPUB 3 book using the generated monochrome woodcut assets. */
export async function createSampleEpubBook(): Promise<EpubBook> {
  const encoder = new TextEncoder();
  const [lighthouse, compass, mapImg] = await Promise.all([
    fetchBytes('/src/assets/images/sample_cover_lighthouse_1797763894625.jpg'),
    fetchBytes('/src/assets/images/sample_cover_compass_1797763894065.jpg'),
    fetchBytes('/src/assets/images/sample_chapter_map_1797763895254.jpg'),
  ]);

  const containerXml = `<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>`;

  const opfXml = `<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="book-uid" xml:lang="en">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="book-uid">urn:isbn:9780998472104</dc:identifier>
    <dc:title id="title-main">The Northern Crossing</dc:title>
    <meta refines="#title-main" property="title-type">main</meta>
    <meta refines="#title-main" property="file-as">Northern Crossing, The</meta>
    <dc:title id="title-sub">A Winter Voyage Across the Labrador Sea</dc:title>
    <meta refines="#title-sub" property="title-type">subtitle</meta>
    <dc:creator id="creator-1">Henrik Lindholm</dc:creator>
    <meta refines="#creator-1" property="role" scheme="marc:relators">aut</meta>
    <meta refines="#creator-1" property="file-as">Lindholm, Henrik</meta>
    <dc:language>en</dc:language>
    <dc:publisher>Nufolio Press</dc:publisher>
    <dc:date>2026-10-14</dc:date>
    <dc:subject>Maritime History</dc:subject>
    <dc:subject>North Atlantic</dc:subject>
    <dc:rights>Copyright © 2026 Nufolio Press. All rights reserved.</dc:rights>
    <dc:description>An illustrated field chronicle documenting beacons, soundings, and winter crossings between St. John's and the Faroe Islands.</dc:description>
    <meta id="series-1" property="belongs-to-collection">North Atlantic Chronicles</meta>
    <meta refines="#series-1" property="collection-type">series</meta>
    <meta refines="#series-1" property="group-position">1</meta>
    <meta property="dcterms:modified">2026-12-18T14:22:00Z</meta>
    <meta name="cover" content="cover-lighthouse"/>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="cover-lighthouse" href="images/cover-lighthouse.jpg" media-type="image/jpeg" properties="cover-image"/>
    <item id="alt-compass" href="images/alt-compass.jpg" media-type="image/jpeg"/>
    <item id="ch1-map" href="images/ch1-fjord-map.jpg" media-type="image/jpeg"/>
    <item id="cover-page" href="text/cover.xhtml" media-type="application/xhtml+xml"/>
    <item id="ch1" href="text/chapter-01.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine>
    <itemref idref="cover-page"/>
    <itemref idref="ch1"/>
  </spine>
  <guide>
    <reference type="cover" title="Cover" href="text/cover.xhtml"/>
  </guide>
</package>`;

  const entries = new Map<string, Uint8Array>();
  entries.set('META-INF/container.xml', encoder.encode(containerXml));
  entries.set('OEBPS/content.opf', encoder.encode(opfXml));
  entries.set('OEBPS/images/cover-lighthouse.jpg', lighthouse);
  entries.set('OEBPS/images/alt-compass.jpg', compass);
  entries.set('OEBPS/images/ch1-fjord-map.jpg', mapImg);
  entries.set(
    'OEBPS/nav.xhtml',
    encoder.encode(
      '<!DOCTYPE html><html xmlns="http://www.w3.org/1999/xhtml"><head><title>Contents</title></head><body><nav epub:type="toc"><ol><li><a href="text/chapter-01.xhtml">Chapter 1: Departure</a></li></ol></nav></body></html>',
    ),
  );
  entries.set(
    'OEBPS/text/cover.xhtml',
    encoder.encode(
      '<!DOCTYPE html><html xmlns="http://www.w3.org/1999/xhtml"><head><title>Cover</title></head><body><img src="../images/cover-lighthouse.jpg" alt="Cover"/></body></html>',
    ),
  );
  entries.set(
    'OEBPS/text/chapter-01.xhtml',
    encoder.encode(
      '<!DOCTYPE html><html xmlns="http://www.w3.org/1999/xhtml"><head><title>Chapter 1</title></head><body><h1>Chapter 1: Departure</h1><p>At dusk the harbour bell cleared the fog bank above Signal Hill.</p><img src="../images/ch1-fjord-map.jpg" alt="Fjord Chart"/></body></html>',
    ),
  );

  const rawSize = Array.from(entries.values()).reduce((sum, b) => sum + b.length, 0);

  return {
    fileName: 'the-northern-crossing.epub',
    originalSizeBytes: rawSize,
    opfPath: 'OEBPS/content.opf',
    opf: parseOpfXml(opfXml),
    entries,
    dirty: false,
  };
}
