import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  type EpubBook,
  type OpfDocument,
  applyCoverId,
  checkedResolveOpfHref,
  decodeXmlText,
  extractDocumentReferences,
  hasExternalDoctype,
  isSafeZipPath,
  isSvgRootDocument,
  percentDecodePath,
  relativeHrefFromOpf,
  resolveOpfHref,
  serializeOpfXml,
  setSeriesInfo,
  sniffImageMediaType,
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
});

describe('CSS URL scanner (REV-09)', () => {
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
});

describe('OPF validation, serialization, and encoding (REV-06, REV-09, REV-14)', () => {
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
