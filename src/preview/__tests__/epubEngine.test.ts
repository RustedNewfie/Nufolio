import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { after, before, describe, it } from 'node:test';
import JSZip from 'jszip';
import {
  type EpubBook,
  MAX_ENTRY_UNCOMPRESSED_BYTES,
  type OpfDocument,
  applyCoverId,
  avifDimensions,
  buildImageInventory,
  checkedResolveOpfHref,
  clearCoverIfMatches,
  decodeXmlText,
  detectProtection,
  protectionBlocksSave,
  exportMaxCompressedEpub,
  extractDocumentReferences,
  formatBytes,
  formatUtcIso8601,
  getActiveCoverId,
  getFirstDc,
  getMetaProperty,
  getNestedFlattenWarnings,
  getSeriesInfo,
  hasExternalDoctype,
  isReferencingDoc,
  isSafeZipPath,
  isSvgRootDocument,
  loadPrefs,
  mimeForImageName,
  nextUniqueImageLocation,
  nextUniqueManifestId,
  openEpubFile,
  parseOpfXml,
  percentDecodePath,
  promoteOrphanImage,
  relativeHrefFromOpf,
  resolveOpfHref,
  savePrefs,
  serializeOpfXml,
  setFirstDc,
  setMetaProperty,
  setSeriesInfo,
  sniffImageMediaType,
  touchModifiedNow,
  unescapeXmlRefValue,
  uniqueIdentifierValue,
  validateImageBytes,
  validateOpf,
} from '../epubEngine';
import { fillTemplate, getTranslations } from '../i18n';

interface ShimAttr {
  name: string;
  value: string;
}

interface ShimText {
  nodeType: 3;
  nodeValue: string;
}

interface ShimElement {
  nodeType: 1;
  tagName: string;
  localName: string;
  attributes: ShimAttr[];
  children: ShimElement[];
  childNodes: Array<ShimElement | ShimText>;
  textContent: string;
  getAttribute(name: string): string | null;
}

function unescapeAttrText(s: string): string {
  return s
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&#(\d+);/g, (_, d) => String.fromCodePoint(Number(d)))
    .replace(/&#x([0-9a-fA-F]+);/g, (_, h) => String.fromCodePoint(parseInt(h, 16)))
    .replace(/&amp;/g, '&');
}

function escapeXmlShim(s: string): string {
  return s
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function makeShimElement(tagName: string, attributes: ShimAttr[]): ShimElement {
  const colon = tagName.indexOf(':');
  const localName = colon >= 0 ? tagName.slice(colon + 1) : tagName;
  const el: ShimElement = {
    nodeType: 1,
    tagName,
    localName,
    attributes,
    children: [],
    childNodes: [],
    get textContent(): string {
      return this.childNodes
        .map((c) => (c.nodeType === 3 ? c.nodeValue : c.textContent))
        .join('');
    },
    getAttribute(name: string): string | null {
      return this.attributes.find((a) => a.name === name)?.value ?? null;
    },
  };
  return el;
}

function parseXmlToShim(xml: string): { root: ShimElement | null; error: string | null } {
  const stack: ShimElement[] = [];
  let root: ShimElement | null = null;
  let i = 0;
  const s = xml.replace(/^\uFEFF/, '');

  const pushText = (raw: string) => {
    if (!raw || stack.length === 0) return;
    stack[stack.length - 1].childNodes.push({
      nodeType: 3,
      nodeValue: unescapeAttrText(raw),
    });
  };

  while (i < s.length) {
    const lt = s.indexOf('<', i);
    if (lt < 0) {
      pushText(s.slice(i));
      break;
    }
    if (lt > i) pushText(s.slice(i, lt));
    if (s.startsWith('<!--', lt)) {
      const end = s.indexOf('-->', lt + 4);
      if (end < 0) return { root: null, error: 'Unclosed XML comment' };
      i = end + 3;
      continue;
    }
    if (s.startsWith('<?', lt)) {
      const end = s.indexOf('?>', lt + 2);
      if (end < 0) return { root: null, error: 'Unclosed XML PI' };
      i = end + 2;
      continue;
    }
    if (s.startsWith('<![CDATA[', lt)) {
      const end = s.indexOf(']]>', lt + 9);
      if (end < 0) return { root: null, error: 'Unclosed CDATA' };
      if (stack.length > 0) {
        stack[stack.length - 1].childNodes.push({
          nodeType: 3,
          nodeValue: s.slice(lt + 9, end),
        });
      }
      i = end + 3;
      continue;
    }
    if (s.startsWith('<!', lt)) {
      const end = s.indexOf('>', lt + 2);
      if (end < 0) return { root: null, error: 'Unclosed declaration' };
      i = end + 1;
      continue;
    }
    // Find tag end respecting quotes
    let j = lt + 1;
    let quote: string | null = null;
    while (j < s.length) {
      const ch = s[j];
      if (quote) {
        if (ch === quote) quote = null;
      } else if (ch === '"' || ch === "'") {
        quote = ch;
      } else if (ch === '>') {
        break;
      }
      j++;
    }
    if (j >= s.length) return { root: null, error: 'Unclosed tag' };
    const body = s.slice(lt + 1, j).trim();
    i = j + 1;
    if (body.startsWith('/')) {
      const closeName = body.slice(1).trim();
      const top = stack.pop();
      if (!top || top.tagName !== closeName) {
        return { root: null, error: `Mismatched closing tag </${closeName}>` };
      }
      continue;
    }
    const selfClosing = body.endsWith('/');
    const clean = selfClosing ? body.slice(0, -1).trim() : body;
    const spaceIdx = clean.search(/\s/);
    const tagName = spaceIdx < 0 ? clean : clean.slice(0, spaceIdx);
    const attrPart = spaceIdx < 0 ? '' : clean.slice(spaceIdx + 1);
    const attrs: ShimAttr[] = [];
    const attrRe = /([^\s=/>]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g;
    let m: RegExpExecArray | null;
    while ((m = attrRe.exec(attrPart)) !== null) {
      attrs.push({ name: m[1], value: unescapeAttrText(m[2] ?? m[3] ?? '') });
    }
    const el = makeShimElement(tagName, attrs);
    if (stack.length > 0) {
      const parent = stack[stack.length - 1];
      parent.children.push(el);
      parent.childNodes.push(el);
    } else if (!root) {
      root = el;
    } else {
      return { root: null, error: 'Multiple root elements' };
    }
    if (!selfClosing) stack.push(el);
  }
  if (stack.length > 0) return { root: null, error: `Unclosed tag <${stack[stack.length - 1].tagName}>` };
  if (!root) return { root: null, error: 'Empty XML document' };
  return { root, error: null };
}

class ShimDOMParser {
  parseFromString(xmlText: string) {
    const parsed = parseXmlToShim(xmlText);
    const docEl = parsed.root ?? makeShimElement('parsererror', []);
    return {
      documentElement: docEl,
      querySelector(sel: string) {
        if (sel === 'parsererror' && parsed.error) {
          return { textContent: parsed.error };
        }
        return null;
      },
      getElementsByTagNameNS(_ns: string, name: string) {
        const out: ShimElement[] = [];
        const walk = (el: ShimElement) => {
          if (el.localName === name || el.tagName === name) out.push(el);
          for (const ch of el.children) walk(ch);
        };
        if (parsed.root) walk(parsed.root);
        return out;
      },
    };
  }
}

class ShimXMLSerializer {
  serializeToString(node: ShimElement): string {
    const attrs = node.attributes.map((a) => ` ${a.name}="${escapeXmlShim(a.value)}"`).join('');
    if (node.childNodes.length === 0) {
      return `<${node.tagName}${attrs}/>`;
    }
    const inner = node.childNodes
      .map((c) => (c.nodeType === 3 ? escapeXmlShim(c.nodeValue) : this.serializeToString(c)))
      .join('');
    return `<${node.tagName}${attrs}>${inner}</${node.tagName}>`;
  }
}

function makeOpf(overrides: Partial<OpfDocument> = {}): OpfDocument {
  return {
    version: '3.0',
    packageAttrs: {
      xmlns: 'http://www.idpf.org/2007/opf',
      version: '3.0',
      'unique-identifier': 'uid',
    },
    metadataAttrs: {
      'xmlns:dc': 'http://purl.org/dc/elements/1.1/',
    },
    metadata: [
      { uid: 1, kind: 'dc', name: 'dc:identifier', value: 'urn:uuid:test', attrs: { id: 'uid' } },
      { uid: 2, kind: 'dc', name: 'dc:title', value: 'Sample', attrs: {} },
      { uid: 3, kind: 'dc', name: 'dc:language', value: 'en', attrs: {} },
    ],
    manifest: [
      { id: 'cover-img', href: 'images/cover.png', mediaType: 'image/png' },
    ],
    spineRaw: '<spine/>',
    guideRaw: null,
    nextUid: 4,
    ...overrides,
  };
}

function makeIsoBox(type: string, payload: Uint8Array): Uint8Array {
  const out = new Uint8Array(8 + payload.byteLength);
  const view = new DataView(out.buffer);
  view.setUint32(0, out.byteLength, false);
  for (let i = 0; i < 4; i++) out[4 + i] = type.charCodeAt(i);
  out.set(payload, 8);
  return out;
}

function concatBytes(...parts: Uint8Array[]): Uint8Array {
  const total = parts.reduce((sum, p) => sum + p.byteLength, 0);
  const out = new Uint8Array(total);
  let offset = 0;
  for (const p of parts) {
    out.set(p, offset);
    offset += p.byteLength;
  }
  return out;
}

function makeValidAvif(width: number, height: number): Uint8Array {
  const ftyp = makeIsoBox('ftyp', new TextEncoder().encode('avif\0\0\0\0avif'));
  const ispePayload = new Uint8Array(12);
  const view = new DataView(ispePayload.buffer);
  view.setUint32(4, width, false);
  view.setUint32(8, height, false);
  const ispe = makeIsoBox('ispe', ispePayload);
  const ipco = makeIsoBox('ipco', ispe);
  const iprp = makeIsoBox('iprp', ipco);
  const metaPayload = concatBytes(new Uint8Array(4), iprp);
  const meta = makeIsoBox('meta', metaPayload);
  return concatBytes(ftyp, meta);
}

describe('decodeXmlText (REV-03)', () => {
  it('decodes UTF-8 and strips BOM', () => {
    const bytes = new Uint8Array([0xef, 0xbb, 0xbf, ...new TextEncoder().encode('<root/>')]);
    assert.equal(decodeXmlText(bytes), '<root/>');
  });

  it('decodes UTF-16LE with BOM', () => {
    const text = '<?xml version="1.0"?><package/>';
    const out = new Uint8Array(2 + text.length * 2);
    out[0] = 0xff;
    out[1] = 0xfe;
    for (let i = 0; i < text.length; i++) {
      out[2 + i * 2] = text.charCodeAt(i);
      out[2 + i * 2 + 1] = 0;
    }
    assert.equal(decodeXmlText(out), text);
  });

  it('decodes BOMless UTF-16BE <?xml declaration', () => {
    const text = '<?xml version="1.0"?><package/>';
    const out = new Uint8Array(text.length * 2);
    for (let i = 0; i < text.length; i++) {
      out[i * 2] = 0;
      out[i * 2 + 1] = text.charCodeAt(i);
    }
    assert.equal(decodeXmlText(out), text);
  });

  it('rejects truncated odd-byte UTF-16', () => {
    assert.throws(() => decodeXmlText(new Uint8Array([0xff, 0xfe, 0x3c])));
  });
});

describe('image sniffing and SVG hardening (REV-06)', () => {
  it('accepts avif/avis brands and rejects mif1/msf1', () => {
    const makeFtyp = (brand: string) =>
      new Uint8Array([
        0, 0, 0, 12,
        0x66, 0x74, 0x79, 0x70, // ftyp
        brand.charCodeAt(0), brand.charCodeAt(1), brand.charCodeAt(2), brand.charCodeAt(3),
      ]);
    assert.equal(sniffImageMediaType(makeFtyp('avif')), 'image/avif');
    assert.equal(sniffImageMediaType(makeFtyp('avis')), 'image/avif');
    assert.equal(sniffImageMediaType(makeFtyp('mif1')), null);
    assert.equal(sniffImageMediaType(makeFtyp('msf1')), null);
  });

  it('sniffs SVG even after >4096 bytes of leading XML comment', () => {
    const svg = `<!--${'a'.repeat(5000)}--><svg xmlns="http://www.w3.org/2000/svg"></svg>`;
    const bytes = new TextEncoder().encode(svg);
    assert.equal(sniffImageMediaType(bytes), 'image/svg+xml');
  });

  it('handles quoted > and unclosed DOCTYPE in isSvgRootDocument', () => {
    assert.equal(isSvgRootDocument('<!DOCTYPE svg "a>b"><svg></svg>'), true);
    assert.equal(isSvgRootDocument('<!DOCTYPE svg [<!ELEMENT svg ANY>'), false);
    assert.equal(isSvgRootDocument('<!DOCTYPE svg><html/>'), false);
  });

  it('ignores SYSTEM/PUBLIC mentions inside XML comments', () => {
    const safeSvg = '<!-- <!DOCTYPE svg SYSTEM "evil"> --><svg></svg>';
    assert.equal(hasExternalDoctype(safeSvg), false);
    assert.equal(validateImageBytes('safe.svg', 'image/svg+xml', new TextEncoder().encode(safeSvg)), null);

    const evilSvg = '<!DOCTYPE svg SYSTEM "https://example.invalid/x.dtd"><svg></svg>';
    assert.equal(hasExternalDoctype(evilSvg), true);
    assert.match(
      validateImageBytes('evil.svg', 'image/svg+xml', new TextEncoder().encode(evilSvg)) ?? '',
      /external DOCTYPE/,
    );
  });

  it('rejects gzipped SVG using .svg extension', () => {
    const gz = new Uint8Array([0x1f, 0x8b, 0x08, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert.match(validateImageBytes('icon.svg', 'image/svg+xml', gz) ?? '', /\.svgz/);
  });

  it('validates AVIF dimensions via strict ISOBMFF ispe box walking (AUD-13)', () => {
    const valid = makeValidAvif(640, 480);
    assert.deepEqual(avifDimensions(valid), { width: 640, height: 480 });
    assert.equal(validateImageBytes('cover.avif', 'image/avif', valid), null);

    const spoofed = concatBytes(
      makeIsoBox('ftyp', new TextEncoder().encode('avif\0\0\0\0avif')),
      makeIsoBox('free', new TextEncoder().encode('ispe\0\0\0\0\0\0\x01\0\0\0\x01\0')),
    );
    assert.equal(avifDimensions(spoofed), null);
    assert.match(validateImageBytes('spoof.avif', 'image/avif', spoofed) ?? '', /ispe/);

    const oversized = makeValidAvif(20_000, 100);
    assert.match(validateImageBytes('huge.avif', 'image/avif', oversized) ?? '', /exceed allowed bounds/);
  });
});

describe('CSS URL scanner and XML entities (REV-09, AUD-04, AUD-16b)', () => {
  it('ignores url(...) inside quoted CSS strings and handles escapes', () => {
    const css = `
      .a::before { content: "url(fake.png)"; }
      .b { background: url("images/a\\"b.png"); }
      .c { background: url(images/c\\)d.png); }
      .d { background: url('images/real.jpg'); }
    `;
    const refs = extractDocumentReferences('OEBPS/styles/main.css', css);
    assert.equal(refs.has('OEBPS/styles/fake.png'), false);
    assert.equal(refs.has('OEBPS/styles/images/a"b.png'), true);
    assert.equal(refs.has('OEBPS/styles/images/c)d.png'), true);
    assert.equal(refs.has('OEBPS/styles/images/real.jpg'), true);
  });

  it('safely handles invalid, out-of-range, and surrogate numeric XML entities (AUD-04)', () => {
    assert.equal(unescapeXmlRefValue('&#65;'), 'A');
    assert.equal(unescapeXmlRefValue('&#x110000;'), '&#x110000;');
    assert.equal(unescapeXmlRefValue('&#99999999;'), '&#99999999;');
    assert.equal(unescapeXmlRefValue('&#xD800;'), '&#xD800;');
    assert.equal(unescapeXmlRefValue('&#57343;'), '&#57343;');
  });

  it('handles quoted > in DOCTYPE and entity-encoded <style> URLs (AUD-16b)', () => {
    const xhtml = `<!DOCTYPE html [<!ENTITY foo "a>b">]>
      <html><head><style>body { background: url(&#39;images/bg.png&#39;); }</style></head>
      <body><img src="images/real.png"/></body></html>`;
    const refs = extractDocumentReferences('OEBPS/text/ch1.xhtml', xhtml);
    assert.equal(refs.has('OEBPS/text/images/bg.png'), true);
    assert.equal(refs.has('OEBPS/text/images/real.png'), true);
  });
});

describe('OPF validation, serialization, and encoding (REV-06, REV-09, REV-14, AUD-12)', () => {
  it('flags empty non-required dc:* metadata entries', () => {
    const opf = makeOpf({
      metadata: [
        { uid: 1, kind: 'dc', name: 'dc:identifier', value: 'urn:uuid:test', attrs: { id: 'uid' } },
        { uid: 2, kind: 'dc', name: 'dc:title', value: 'Sample', attrs: {} },
        { uid: 3, kind: 'dc', name: 'dc:language', value: 'en', attrs: {} },
        { uid: 4, kind: 'dc', name: 'dc:subject', value: '   ', attrs: {} },
      ],
    });
    const book: EpubBook = {
      fileName: 'test.epub',
      originalSizeBytes: 100,
      opfPath: 'OEBPS/content.opf',
      opf,
      entries: new Map([['OEBPS/images/cover.png', new Uint8Array([1])]]),
      dirty: false,
    };
    const issues = validateOpf(book);
    assert.equal(issues.some((i) => i.field === 'dc:subject'), true);
  });

  it('serializes empty <link> and <meta> as self-closing tags', () => {
    const opf = makeOpf({
      metadata: [
        { uid: 1, kind: 'dc', name: 'dc:identifier', value: 'urn:uuid:test', attrs: { id: 'uid' } },
        { uid: 2, kind: 'dc', name: 'dc:title', value: 'Sample', attrs: {} },
        { uid: 3, kind: 'dc', name: 'dc:language', value: 'en', attrs: {} },
        { uid: 4, kind: 'link', name: 'link', value: '', attrs: { rel: 'record', href: 'meta.xml' } },
        { uid: 5, kind: 'meta', name: 'meta', value: '', attrs: { name: 'cover', content: 'cover-img' } },
      ],
    });
    const xml = serializeOpfXml(opf);
    assert.match(xml, /<link rel="record" href="meta\.xml"\/>/);
    assert.match(xml, /<meta name="cover" content="cover-img"\/>/);
  });

  it('preserves unedited nested metadata XML and warns only after edit (AUD-12)', () => {
    const opf = makeOpf({
      metadata: [
        { uid: 1, kind: 'dc', name: 'dc:identifier', value: 'urn:uuid:test', attrs: { id: 'uid' } },
        { uid: 2, kind: 'dc', name: 'dc:title', value: 'Sample', attrs: {} },
        { uid: 3, kind: 'dc', name: 'dc:language', value: 'en', attrs: {} },
        { uid: 4, kind: 'dc', name: 'dc:description', value: 'One Two', attrs: {} },
      ],
      nestedMetaXml: {
        4: {
          value: 'One Two',
          attrsJson: '{}',
          rawXml: '<dc:description><p>One</p><p>Two</p></dc:description>',
        },
      },
      nextUid: 5,
    });
    assert.deepEqual(getNestedFlattenWarnings(opf), []);
    assert.match(serializeOpfXml(opf), /<p>One<\/p><p>Two<\/p>/);

    const edited: OpfDocument = {
      ...opf,
      metadata: opf.metadata.map((m) => (m.uid === 4 ? { ...m, value: 'Edited' } : m)),
    };
    assert.deepEqual(getNestedFlattenWarnings(edited), ['dc:description']);
    assert.match(serializeOpfXml(edited), /<dc:description>Edited<\/dc:description>/);
  });

  it('rejects promoting invalid orphan image bytes (AUD-12)', () => {
    const book: EpubBook = {
      fileName: 'test.epub',
      originalSizeBytes: 100,
      opfPath: 'OEBPS/content.opf',
      opf: makeOpf(),
      entries: new Map([
        ['OEBPS/images/fake.png', new TextEncoder().encode('not really a png')],
      ]),
      dirty: false,
    };
    assert.throws(
      () => promoteOrphanImage(book, 'OEBPS/images/fake.png', true, true),
      /file signature/,
    );
  });

  it('enforces entry uncompressed size cap during export (AUD-12)', async () => {
    const oversized = new Uint8Array(MAX_ENTRY_UNCOMPRESSED_BYTES + 1);
    const book: EpubBook = {
      fileName: 'huge.epub',
      originalSizeBytes: oversized.byteLength,
      opfPath: 'OEBPS/content.opf',
      opf: makeOpf(),
      entries: new Map([['OEBPS/images/cover.png', oversized]]),
      dirty: false,
    };
    await assert.rejects(
      exportMaxCompressedEpub(book, 'out.epub', {
        theme: 'light',
        language: 'en',
        autoUpdateModified: false,
        writeEpub2CoverMeta: false,
      }),
      /maximum allowed uncompressed size/,
    );
  });

  it('encodes RFC 3986 reserved sub-delims matching Rust percent_encode_segment', () => {
    const href = relativeHrefFromOpf('OEBPS/content.opf', "OEBPS/images/it's (1)!.png");
    assert.equal(href, 'images/it%27s%20%281%29%21.png');
  });

  it('validates safe ZIP paths and checked href resolution', () => {
    assert.equal(isSafeZipPath('OEBPS/content.opf'), true);
    assert.equal(isSafeZipPath('../evil.opf'), false);
    assert.equal(isSafeZipPath('C:/evil.opf'), false);
    assert.equal(percentDecodePath('a%20b'), 'a b');
    assert.equal(percentDecodePath('bad%ZZ'), null);
    assert.equal(resolveOpfHref('OEBPS/content.opf', 'images/a.png'), 'OEBPS/images/a.png');
    assert.equal(checkedResolveOpfHref('OEBPS/content.opf', '../../escape.png'), null);
  });

  it('updates cover pointers and series info accurately for EPUB 3', () => {
    const withCover = applyCoverId(makeOpf(), 'cover-img', true);
    assert.equal(withCover.manifest[0].properties, 'cover-image');
    assert.equal(
      withCover.metadata.some((m) => m.kind === 'meta' && m.attrs.name === 'cover' && m.attrs.content === 'cover-img'),
      true,
    );
    const withSeries = setSeriesInfo(withCover, 'Fjord Tales', '2');
    assert.equal(
      withSeries.metadata.some((m) => m.attrs.property === 'belongs-to-collection' && m.value === 'Fjord Tales'),
      true,
    );
    assert.equal(
      withSeries.metadata.some((m) => m.attrs.property === 'group-position' && m.value === '2'),
      true,
    );
  });

  it('localizes validateOpf messages when Translations are provided (REV-09)', () => {
    const opf = makeOpf({
      metadata: [{ uid: 1, kind: 'dc', name: 'dc:language', value: 'en', attrs: {} }],
    });
    const book: EpubBook = {
      fileName: 'es.epub',
      originalSizeBytes: 100,
      opfPath: 'OEBPS/content.opf',
      opf,
      entries: new Map(),
      dirty: false,
    };
    const es = getTranslations('es');
    const issues = validateOpf(book, es);
    assert.equal(
      issues.some((i) => i.message.includes('Falta el campo obligatorio')),
      true,
    );
  });

  it('reports compression progress ticks from 0 to 100 on export (REV-11)', async () => {
    const book: EpubBook = {
      fileName: 'progress.epub',
      originalSizeBytes: 100,
      opfPath: 'OEBPS/content.opf',
      opf: makeOpf(),
      entries: new Map([['OEBPS/images/cover.png', new Uint8Array([1, 2, 3, 4])]]),
      dirty: false,
    };
    const ticks: number[] = [];
    await exportMaxCompressedEpub(
      book,
      'progress.epub',
      {
        theme: 'light',
        language: 'en',
        autoUpdateModified: false,
        writeEpub2CoverMeta: false,
      },
      (pct) => ticks.push(pct),
    );
    assert.equal(ticks[0], 0);
    assert.equal(ticks[ticks.length - 1], 100);
  });
});

describe('parseOpfXml and openEpubFile with streaming ZIP guards (REV-06, REV-10)', () => {
  const prevDOMParser = globalThis.DOMParser;
  const prevXMLSerializer = globalThis.XMLSerializer;

  before(() => {
    (globalThis as Record<string, unknown>).DOMParser = ShimDOMParser;
    (globalThis as Record<string, unknown>).XMLSerializer = ShimXMLSerializer;
  });

  after(() => {
    (globalThis as Record<string, unknown>).DOMParser = prevDOMParser;
    (globalThis as Record<string, unknown>).XMLSerializer = prevXMLSerializer;
  });

  it('parses EPUB 2 & 3 OPF, preserves nested metadata, and rejects missing spine', () => {
    const xml = `<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:123</dc:identifier>
    <dc:title>Old World</dc:title>
    <dc:language>en</dc:language>
    <dc:description><p>One</p><p>Two</p></dc:description>
  </metadata>
  <manifest><item id="c1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/></manifest>
  <spine toc="ncx"><itemref idref="c1"/></spine>
</package>`;
    const doc = parseOpfXml(xml);
    assert.equal(doc.version, '2.0');
    const desc = doc.metadata.find((m) => m.name === 'dc:description');
    assert.equal(desc?.value, 'One Two');
    assert.match(serializeOpfXml(doc), /<p>One<\/p><p>Two<\/p>/);

    assert.throws(
      () => parseOpfXml('<package version="3.0"><metadata/><manifest/></package>'),
      /missing required <spine>/,
    );
    assert.throws(
      () => parseOpfXml('<package version="4.0"><metadata/><manifest/><spine/></package>'),
      /Unsupported OPF version/,
    );
  });

  it('round-trips a exported EPUB via openEpubFile and rejects traversal/collisions', async () => {
    const container = `<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>`;
    const book: EpubBook = {
      fileName: 'roundtrip.epub',
      originalSizeBytes: 512,
      opfPath: 'OEBPS/content.opf',
      opf: makeOpf(),
      entries: new Map([
        ['META-INF/container.xml', new TextEncoder().encode(container)],
        ['OEBPS/images/cover.png', new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10])],
      ]),
      dirty: false,
    };
    const saved = await exportMaxCompressedEpub(book, 'roundtrip.epub', {
      theme: 'light',
      language: 'en',
      autoUpdateModified: false,
      writeEpub2CoverMeta: false,
    });
    const fileLike = new File([saved.blob], 'roundtrip.epub', { type: 'application/epub+zip' });
    const reopened = await openEpubFile(fileLike);
    assert.equal(reopened.opfPath, 'OEBPS/content.opf');
    assert.equal(reopened.opf.metadata.find((m) => m.name === 'dc:title')?.value, 'Sample');

    const badZip = new JSZip();
    badZip.file('mimetype', 'application/epub+zip');
    badZip.file('C:/evil.txt', 'evil');
    const badBlob = await badZip.generateAsync({ type: 'blob' });
    await assert.rejects(
      openEpubFile(new File([badBlob], 'bad.epub')),
      /unsafe ZIP entry path/,
    );

    const traversalContainerZip = new JSZip();
    traversalContainerZip.file('mimetype', 'application/epub+zip');
    traversalContainerZip.file(
      'META-INF/container.xml',
      '<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="../evil.opf" media-type="application/oebps-package+xml"/></rootfiles></container>',
    );
    const traversalBlob = await traversalContainerZip.generateAsync({ type: 'blob' });
    await assert.rejects(
      openEpubFile(new File([traversalBlob], 'traversal.epub')),
      /Invalid or missing OPF rootfile path/,
    );

    const collideZip = new JSZip();
    collideZip.file('mimetype', 'application/epub+zip');
    collideZip.file('OEBPS/a.txt', '1');
    collideZip.file('OEBPS/A.txt', '2');
    const collideBlob = await collideZip.generateAsync({ type: 'blob' });
    await assert.rejects(
      openEpubFile(new File([collideBlob], 'collide.epub')),
      /case-colliding ZIP entry/,
    );
  });

  it('aborts streaming ZIP decompression when uncompressed payload exceeds cap (REV-06)', async () => {
    // 1) Oversized mimetype stream (>1024 bytes) is rejected while streaming.
    const mimeBomb = new JSZip();
    mimeBomb.file('mimetype', 'application/epub+zip' + ' '.repeat(2048), {
      compression: 'DEFLATE',
      compressionOptions: { level: 9 },
    });
    const mimeBlob = await mimeBomb.generateAsync({ type: 'blob' });
    await assert.rejects(
      openEpubFile(new File([mimeBlob], 'mime-bomb.epub')),
      /oversized/,
    );

    // 2) Highly compressible 64 MiB + 64 KiB payload exceeds MAX_ENTRY_UNCOMPRESSED_BYTES via stream guard.
    const bigZip = new JSZip();
    bigZip.file('mimetype', 'application/epub+zip', { compression: 'STORE' });
    bigZip.file('OEBPS/bomb.txt', new Uint8Array(MAX_ENTRY_UNCOMPRESSED_BYTES + 65536), {
      compression: 'DEFLATE',
      compressionOptions: { level: 9 },
    });
    const bigBlob = await bigZip.generateAsync({ type: 'blob' });
    await assert.rejects(
      openEpubFile(new File([bigBlob], 'bomb.epub')),
      /exceeds maximum allowed uncompressed size/,
    );
  });
});

describe('cross-language parity contract vectors (REV-13)', () => {
  const prevDOMParser = globalThis.DOMParser;
  const prevXMLSerializer = globalThis.XMLSerializer;
  before(() => {
    (globalThis as Record<string, unknown>).DOMParser = ShimDOMParser;
    (globalThis as Record<string, unknown>).XMLSerializer = ShimXMLSerializer;
  });
  after(() => {
    (globalThis as Record<string, unknown>).DOMParser = prevDOMParser;
    (globalThis as Record<string, unknown>).XMLSerializer = prevXMLSerializer;
  });
  it('matches every shared vector in tests/fixtures/parity_vectors.tsv', () => {
    const fixturePath = path.resolve(import.meta.dirname, '../../../tests/fixtures/parity_vectors.tsv');
    const raw = fs.readFileSync(fixturePath, 'utf8');
    for (const line of raw.split(/\r?\n/)) {
      const trimmed = line.trim();
      if (!trimmed || trimmed.startsWith('#')) continue;
      const cols = trimmed.split('\t');
      const kind = cols[0];
      switch (kind) {
        case 'RESOLVE_OPF_HREF':
          assert.equal(resolveOpfHref(cols[1], cols[2]), cols[3]);
          break;
        case 'CHECKED_RESOLVE_OPF_HREF':
          assert.equal(checkedResolveOpfHref(cols[1], cols[2]) ?? 'NONE', cols[3]);
          break;
        case 'SAFE_ZIP_PATH':
          assert.equal(String(isSafeZipPath(cols[1])), cols[2]);
          break;
        case 'PERCENT_DECODE':
          assert.equal(percentDecodePath(cols[1]) ?? 'NONE', cols[2]);
          break;
        case 'EXTRACT_REFS': {
          const text = cols[2].replace(/\\n/g, '\n');
          const refs = Array.from(extractDocumentReferences(cols[1], text)).sort().join(',');
          assert.equal(refs, cols[3]);
          break;
        }
        case 'SNIFF_SVG': {
          const text = cols[1].replace(/\\n/g, '\n');
          assert.equal(sniffImageMediaType(new TextEncoder().encode(text)) ?? 'NONE', cols[2]);
          break;
        }
        case 'PROTECTION': {
          const entries = new Map<string, Uint8Array>();
          if (cols[1] !== 'NONE') {
            entries.set('META-INF/encryption.xml', new TextEncoder().encode(cols[1]));
          }
          if (cols[2] === '1') {
            entries.set('META-INF/rights.xml', new TextEncoder().encode('<rights/>'));
          }
          const protection = detectProtection(entries);
          const got = `${[...protection.encryptedEntries].sort().join(',')}|${[...protection.obfuscatedFonts].sort().join(',')}|${protection.hasRights ? 1 : 0}`;
          assert.equal(got, cols[3]);
          break;
        }
        case 'FILL': {
          const pairs: Record<string, string> = {};
          for (const pair of cols[2].split(',')) {
            const eq = pair.indexOf('=');
            if (eq > 0) pairs[pair.slice(0, eq)] = pair.slice(eq + 1);
          }
          assert.equal(fillTemplate(cols[1], pairs), cols[3]);
          break;
        }
        case 'UTC_FORMAT':
          assert.equal(formatUtcIso8601(Number(cols[1])), cols[2]);
          break;
        case 'OPF_MANIFEST_ATTRS': {
          const doc = parseOpfXml(cols[1]);
          const out = serializeOpfXml(doc);
          assert.ok(out.includes(cols[2]), `serialized OPF missing ${cols[2]}: ${out}`);
          assert.ok(out.includes('  Spaced Title  '), out);
          break;
        }
        default:
          assert.fail(`Unknown parity vector kind: ${kind}`);
      }
    }
  });
});

describe('DRM/encryption detection (NO2-02)', () => {
  const prevDOMParser = globalThis.DOMParser;
  before(() => {
    (globalThis as Record<string, unknown>).DOMParser = ShimDOMParser;
  });
  after(() => {
    (globalThis as Record<string, unknown>).DOMParser = prevDOMParser;
  });
  const enc = (algorithm: string, uri: string) =>
    new TextEncoder().encode(
      `<?xml version="1.0"?><encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container" xmlns:enc="http://www.w3.org/2001/04/xmlenc#"><enc:EncryptedData><enc:EncryptionMethod Algorithm="${algorithm}"/><enc:CipherData><enc:CipherReference URI="${uri}"/></enc:CipherData></enc:EncryptedData></encryption>`,
    );
  it('classifies encrypted entries, obfuscated fonts and rights', () => {
    const drm = detectProtection(
      new Map([['META-INF/encryption.xml', enc('http://www.w3.org/2001/04/xmlenc#aes256-cbc', 'OEBPS/images/cover.png')]]),
    );
    assert.deepEqual(drm.encryptedEntries, ['OEBPS/images/cover.png']);
    assert.equal(protectionBlocksSave(drm), true);

    const font = detectProtection(
      new Map([['META-INF/encryption.xml', enc('http://www.idpf.org/2008/embedding', 'OEBPS/fonts/book.otf')]]),
    );
    assert.deepEqual(font.obfuscatedFonts, ['OEBPS/fonts/book.otf']);
    assert.equal(protectionBlocksSave(font), false);

    const rights = detectProtection(new Map([['META-INF/rights.xml', new Uint8Array()]]));
    assert.equal(rights.hasRights, true);
    assert.equal(protectionBlocksSave(rights), true);
    assert.equal(protectionBlocksSave(detectProtection(new Map())), false);
  });
});

describe('metadata, cover, and series helpers', () => {
  it('resolves uniqueIdentifierValue from package attribute or falls back to first dc:identifier', () => {
    const opf = makeOpf({
      packageAttrs: { version: '3.0', 'unique-identifier': 'isbn-id' },
      metadata: [
        { uid: 1, kind: 'dc', name: 'dc:identifier', value: 'urn:uuid:first', attrs: { id: 'other' } },
        { uid: 2, kind: 'dc', name: 'dc:identifier', value: '9780000000001', attrs: { id: 'isbn-id' } },
      ],
    });
    assert.equal(uniqueIdentifierValue(opf), '9780000000001');

    const fallback = makeOpf({
      packageAttrs: { version: '3.0', 'unique-identifier': 'missing' },
      metadata: [{ uid: 1, kind: 'dc', name: 'dc:identifier', value: 'urn:uuid:fb', attrs: {} }],
    });
    assert.equal(uniqueIdentifierValue(fallback), 'urn:uuid:fb');

    const none = makeOpf({ metadata: [] });
    assert.equal(uniqueIdentifierValue(none), null);
  });

  it('reads/updates dc entries and meta properties, removing blank refined meta', () => {
    let opf = makeOpf();
    assert.equal(getFirstDc(opf, 'dc:title'), 'Sample');
    assert.equal(getFirstDc(opf, 'dc:publisher'), '');

    opf = setFirstDc(opf, 'dc:title', 'Updated');
    opf = setFirstDc(opf, 'dc:publisher', 'Nufolio Press');
    assert.equal(getFirstDc(opf, 'dc:title'), 'Updated');
    assert.equal(getFirstDc(opf, 'dc:publisher'), 'Nufolio Press');

    opf = setMetaProperty(opf, 'dcterms:modified', '2026-01-01T00:00:00Z');
    assert.equal(getMetaProperty(opf, 'dcterms:modified'), '2026-01-01T00:00:00Z');

    // Blank unrefined value is ignored when absent
    const before = opf.metadata.length;
    opf = setMetaProperty(opf, 'schema:accessMode', '   ');
    assert.equal(opf.metadata.length, before);

    // Blank refined value deletes the existing refined entry
    opf = setMetaProperty(opf, 'role', 'aut', '#c1');
    assert.equal(getMetaProperty(opf, 'role'), 'aut');
    opf = setMetaProperty(opf, 'role', '  ', '#c1');
    assert.equal(getMetaProperty(opf, 'role'), '');
  });

  it('prefers EPUB 3 cover-image, falls back to EPUB 2 meta, and clears only matching ID', () => {
    const both = makeOpf({
      manifest: [
        { id: 'c3', href: 'images/c3.png', mediaType: 'image/png', properties: 'cover-image' },
        { id: 'c2', href: 'images/c2.png', mediaType: 'image/png' },
      ],
      metadata: [
        ...makeOpf().metadata,
        { uid: 10, kind: 'meta', name: 'meta', value: '', attrs: { name: 'cover', content: 'c2' } },
      ],
      nextUid: 11,
    });
    assert.equal(getActiveCoverId(both), 'c3');

    // Non-matching clear is a no-op for c3
    const untouched = clearCoverIfMatches(both, 'other');
    assert.equal(getActiveCoverId(untouched), 'c3');

    // Clearing c3 reveals fallback c2; clearing c2 clears completely
    const afterC3 = clearCoverIfMatches(both, 'c3');
    assert.equal(getActiveCoverId(afterC3), 'c2');
    assert.equal(getActiveCoverId(clearCoverIfMatches(afterC3, 'c2')), null);
  });

  it('round-trips and clears series info for both EPUB 2 and EPUB 3', () => {
    let opf3 = setSeriesInfo(makeOpf(), 'Northern Sea', '3');
    assert.deepEqual(getSeriesInfo(opf3), { name: 'Northern Sea', position: '3' });
    opf3 = setSeriesInfo(opf3, 'Northern Sea Revised', '');
    assert.deepEqual(getSeriesInfo(opf3), { name: 'Northern Sea Revised', position: '' });
    opf3 = setSeriesInfo(opf3, '', '');
    assert.deepEqual(getSeriesInfo(opf3), { name: '', position: '' });

    let opf2 = makeOpf({ version: '2.0' });
    opf2 = setSeriesInfo(opf2, 'Fjord Tales', '1.5');
    assert.deepEqual(getSeriesInfo(opf2), { name: 'Fjord Tales', position: '1.5' });
    opf2 = setSeriesInfo(opf2, '', '');
    assert.deepEqual(getSeriesInfo(opf2), { name: '', position: '' });
  });

  it('updates dcterms:modified on EPUB 3 only with valid UTC ISO-8601', () => {
    const updated3 = touchModifiedNow(makeOpf());
    assert.match(
      getMetaProperty(updated3, 'dcterms:modified'),
      /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/,
    );

    const opf2 = makeOpf({ version: '2.0' });
    assert.equal(touchModifiedNow(opf2), opf2);
  });
});

describe('format, MIME, naming, prefs, and inventory helpers', () => {
  it('formats byte counts across B, KB, and MB boundaries', () => {
    assert.equal(formatBytes(0), '0 B');
    assert.equal(formatBytes(1023), '1023 B');
    assert.equal(formatBytes(1024), '1.0 KB');
    assert.equal(formatBytes(1536), '1.5 KB');
    assert.equal(formatBytes(1024 * 1024), '1.00 MB');
  });

  it('resolves image MIME types matching Rust Path::extension semantics', () => {
    assert.equal(mimeForImageName('cover.JPG'), 'image/jpeg');
    assert.equal(mimeForImageName('OEBPS/art.svgz'), 'image/svg+xml');
    assert.equal(mimeForImageName('photo.avif'), 'image/avif');
    assert.equal(mimeForImageName('pic.webp'), 'image/webp');
    assert.equal(mimeForImageName('anim.gif'), 'image/gif');
    assert.equal(mimeForImageName('png'), null);
    assert.equal(mimeForImageName('.png'), null);
    assert.equal(mimeForImageName('OEBPS/.png'), null);
    assert.equal(mimeForImageName('book.epub'), null);
  });

  it('classifies referencing document extensions case-insensitively', () => {
    for (const p of ['a.xhtml', 'b.HTML', 'c.htm', 'd.css', 'e.ncx', 'f.SVG']) {
      assert.equal(isReferencingDoc(p), true, p);
    }
    for (const p of ['a.jpg', 'b.opf', 'c.xml', 'd.txt']) {
      assert.equal(isReferencingDoc(p), false, p);
    }
  });

  it('generates collision-free image paths and manifest IDs', () => {
    const opf = makeOpf({
      manifest: [
        { id: 'cover', href: 'images/cover.png', mediaType: 'image/png' },
        { id: 'ch1', href: 'text/ch1.xhtml', mediaType: 'application/xhtml+xml' },
      ],
    });
    const entries = new Map<string, Uint8Array>([
      ['OEBPS/images/Cover.png', new Uint8Array([1])],
    ]);
    assert.deepEqual(nextUniqueImageLocation('OEBPS/content.opf', opf, entries, 'cover.png'), {
      href: 'images/cover-1.png',
      archivePath: 'OEBPS/images/cover-1.png',
    });
    assert.deepEqual(nextUniqueImageLocation('OEBPS/content.opf', opf, new Map(), '.png'), {
      href: 'images/image.png',
      archivePath: 'OEBPS/images/image.png',
    });
    assert.equal(nextUniqueManifestId(opf, 'cover.png'), 'cover_1');
    assert.equal(nextUniqueManifestId(opf, '123.png'), 'img_123');
    assert.equal(nextUniqueManifestId(opf, '.png'), 'image');
  });

  it('loads and saves prefs with recovery for corrupt JSON and invalid fields', () => {
    const g = globalThis as Record<string, unknown>;
    const prevWindow = g.window;
    const store = new Map<string, string>();
    g.window = {
      localStorage: {
        getItem: (k: string) => store.get(k) ?? null,
        setItem: (k: string, v: string) => {
          store.set(k, v);
        },
      },
    };
    try {
      const saved = {
        theme: 'dark' as const,
        language: 'pl' as const,
        autoUpdateModified: false,
        writeEpub2CoverMeta: false,
      };
      savePrefs(saved);
      assert.deepEqual(loadPrefs(), saved);

      store.set('nufolio_prefs_v1', '{not valid json');
      assert.equal(loadPrefs().theme, 'light');

      store.set(
        'nufolio_prefs_v1',
        JSON.stringify({ theme: 'purple', language: 'xx', autoUpdateModified: 'yes' }),
      );
      const recovered = loadPrefs();
      assert.equal(recovered.theme, 'light');
      assert.equal(recovered.autoUpdateModified, true);
      assert.equal(recovered.writeEpub2CoverMeta, true);
    } finally {
      g.window = prevWindow;
    }
  });

  it('builds image inventory with cover sorting, orphans, and XHTML/CSS ref counts', async () => {
    const g = globalThis as Record<string, unknown>;
    const prevImage = g.Image;
    const prevCreateUrl = URL.createObjectURL;
    let urlSeq = 0;
    URL.createObjectURL = () => `blob:test-${++urlSeq}`;
    g.Image = class FakeImage {
      naturalWidth = 42;
      naturalHeight = 24;
      onload: (() => void) | null = null;
      onerror: (() => void) | null = null;
      set src(_v: string) {
        queueMicrotask(() => this.onload?.());
      }
    };
    try {
      const opf = applyCoverId(
        makeOpf({
          manifest: [
            { id: 'img-a', href: 'images/a.png', mediaType: 'image/png' },
            { id: 'cover-img', href: 'images/cover.png', mediaType: 'image/png' },
          ],
        }),
        'cover-img',
        false,
      );
      const enc = new TextEncoder();
      const book: EpubBook = {
        fileName: 'inv.epub',
        originalSizeBytes: 100,
        opfPath: 'OEBPS/content.opf',
        opf,
        entries: new Map([
          ['OEBPS/images/a.png', new Uint8Array([1, 2])],
          ['OEBPS/images/cover.png', new Uint8Array([3, 4, 5])],
          ['OEBPS/images/orphan.jpg', new Uint8Array([6])],
          ['OEBPS/text/ch1.xhtml', enc.encode('<img src="../images/a.png"/>')],
          ['OEBPS/styles/main.css', enc.encode('body{background:url(../images/a.png)}')],
        ]),
        dirty: false,
      };
      const inv = await buildImageInventory(book);
      assert.equal(inv.length, 3);
      assert.equal(inv[0].id, 'cover-img');
      assert.equal(inv[0].isCover, true);
      assert.equal(inv[0].width, 42);
      assert.equal(inv[0].height, 24);
      const a = inv.find((x) => x.id === 'img-a');
      assert.equal(a?.xhtmlRefs, 2);
      assert.equal(a?.isOrphan, false);
      const orphan = inv.find((x) => x.isOrphan);
      assert.equal(orphan?.archivePath, 'OEBPS/images/orphan.jpg');
      assert.equal(orphan?.xhtmlRefs, 0);
    } finally {
      URL.createObjectURL = prevCreateUrl;
      g.Image = prevImage;
    }
  });
});
