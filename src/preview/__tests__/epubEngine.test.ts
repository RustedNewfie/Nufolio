import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  type EpubBook,
  MAX_ENTRY_UNCOMPRESSED_BYTES,
  type OpfDocument,
  applyCoverId,
  avifDimensions,
  checkedResolveOpfHref,
  decodeXmlText,
  exportMaxCompressedEpub,
  extractDocumentReferences,
  getNestedFlattenWarnings,
  hasExternalDoctype,
  isSafeZipPath,
  isSvgRootDocument,
  percentDecodePath,
  promoteOrphanImage,
  relativeHrefFromOpf,
  resolveOpfHref,
  serializeOpfXml,
  setSeriesInfo,
  sniffImageMediaType,
  unescapeXmlRefValue,
  validateImageBytes,
  validateOpf,
} from '../epubEngine';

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
});
