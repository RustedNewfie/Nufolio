import {
  ArrowDown,
  ArrowUp,
  BookOpen,
  Check,
  Code2,
  FolderOpen,
  ImagePlus,
  Info,
  Moon,
  Plus,
  Save,
  Settings,
  Sun,
  Trash2,
  Upload,
  X,
} from 'lucide-react';
import { type DragEvent, useEffect, useMemo, useRef, useState } from 'react';
import { AboutModal } from './AboutModal';
import {
  type EpubBook,
  type ImageAsset,
  MARC_RELATORS,
  type MetaEntry,
  type Prefs,
  applyCoverId,
  buildImageInventory,
  clearCoverIfMatches,
  createSampleEpubBook,
  exportMaxCompressedEpub,
  formatBytes,
  getFirstDc,
  getMetaProperty,
  getSeriesInfo,
  loadPrefs,
  mimeForImageName,
  nextUniqueImageLocation,
  nextUniqueManifestId,
  openEpubFile,
  resolveOpfHref,
  savePrefs,
  serializeOpfXml,
  setFirstDc,
  setMetaProperty,
  setSeriesInfo,
} from './epubEngine';
import { SettingsModal } from './SettingsModal';
import { getTranslations } from './i18n';

type EditorTab = 'metadata' | 'tags' | 'xml';
type LogKind = 'info' | 'success' | 'warning' | 'error';

interface LogMessage {
  kind: LogKind;
  text: string;
}

function triggerDownload(blob: Blob, fileName: string) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = fileName;
  document.body.appendChild(a);
  a.click();
  a.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1500);
}

export function EInkEditorPreview() {
  const [prefs, setPrefs] = useState<Prefs>(() => loadPrefs());
  const [book, setBook] = useState<EpubBook | null>(null);
  const [images, setImages] = useState<ImageAsset[]>([]);
  const [selectedImgPath, setSelectedImgPath] = useState<string | null>(null);
  const [activeTab, setActiveTab] = useState<EditorTab>('metadata');
  const [showSettings, setShowSettings] = useState(false);
  const [showAbout, setShowAbout] = useState(false);
  const [showSaveAs, setShowSaveAs] = useState(false);
  const [saveAsName, setSaveAsName] = useState('');
  const [pendingRemove, setPendingRemove] = useState<ImageAsset | null>(null);
  const [isDragging, setIsDragging] = useState(false);
  const [loadingSample, setLoadingSample] = useState(true);
  const [log, setLog] = useState<LogMessage>({
    kind: 'info',
    text: 'Ready · Open or drop a single .epub file to edit metadata and cover.',
  });

  const epubInputRef = useRef<HTMLInputElement | null>(null);
  const imageInputRef = useRef<HTMLInputElement | null>(null);
  const prevUrlsRef = useRef<string[]>([]);

  const isDark = prefs.theme === 'dark';
  const tr = getTranslations(prefs.language);

  // Keep Tailwind dark class synchronized with E-Ink theme selection
  useEffect(() => {
    document.documentElement.classList.toggle('dark', isDark);
    return () => {
      document.documentElement.classList.remove('dark');
    };
  }, [isDark]);

  // Load sample EPUB on first render so the cover preview and editor are immediately interactive
  useEffect(() => {
    let active = true;
    createSampleEpubBook()
      .then((sample) => {
        if (!active) return;
        setBook(sample);
        setLog({
          kind: 'info',
          text: `Loaded sample ${sample.fileName} · EPUB ${sample.opf.version} · 3 images`,
        });
      })
      .catch((err) => {
        if (!active) return;
        setLog({
          kind: 'error',
          text: `Could not load sample EPUB: ${err instanceof Error ? err.message : String(err)}`,
        });
      })
      .finally(() => {
        if (active) setLoadingSample(false);
      });
    return () => {
      active = false;
    };
  }, []);

  // Rebuild image inventory & revoke stale object URLs whenever book archive/manifest changes
  useEffect(() => {
    let cancelled = false;
    if (!book) {
      prevUrlsRef.current.forEach((u) => URL.revokeObjectURL(u));
      prevUrlsRef.current = [];
      setImages([]);
      setSelectedImgPath(null);
      return;
    }

    buildImageInventory(book).then((inv) => {
      if (cancelled) {
        inv.forEach((i) => URL.revokeObjectURL(i.objectUrl));
        return;
      }
      prevUrlsRef.current.forEach((u) => URL.revokeObjectURL(u));
      prevUrlsRef.current = inv.map((i) => i.objectUrl);
      setImages(inv);
      setSelectedImgPath((prev) => {
        if (prev && inv.some((i) => i.archivePath === prev)) return prev;
        return inv.find((i) => i.isCover)?.archivePath ?? inv[0]?.archivePath ?? null;
      });
    });

    return () => {
      cancelled = true;
    };
  }, [book]);

  const selectedImage = useMemo(
    () => images.find((i) => i.archivePath === selectedImgPath) ?? images[0] ?? null,
    [images, selectedImgPath],
  );

  const opfXml = useMemo(() => (book ? serializeOpfXml(book.opf) : ''), [book]);

  const mutateBook = (fn: (prev: EpubBook) => EpubBook) => {
    setBook((prev) => (prev ? { ...fn(prev), dirty: true } : prev));
  };

  const handleOpenFile = async (file: File) => {
    if (!file.name.toLowerCase().endsWith('.epub')) {
      setLog({ kind: 'error', text: 'Please select a valid .epub file (one file at a time).' });
      return;
    }
    try {
      const opened = await openEpubFile(file);
      setBook(opened);
      setActiveTab('metadata');
      setLog({
        kind: 'info',
        text: `Opened ${opened.fileName} · EPUB ${opened.opf.version} · ${formatBytes(opened.originalSizeBytes)}`,
      });
    } catch (err) {
      setLog({
        kind: 'error',
        text: `Failed to open EPUB: ${err instanceof Error ? err.message : String(err)}`,
      });
    }
  };

  const handleDrop = (e: DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    setIsDragging(false);
    const file = e.dataTransfer.files?.[0];
    if (file) void handleOpenFile(file);
  };

  const handleAddImage = async (file: File) => {
    if (!book) return;
    const mediaType = mimeForImageName(file.name);
    if (!mediaType) {
      setLog({
        kind: 'error',
        text: `Unsupported image type "${file.name}". Use PNG, JPEG, WebP, GIF, or SVG.`,
      });
      return;
    }
    const bytes = new Uint8Array(await file.arrayBuffer());
    const { href, archivePath } = nextUniqueImageLocation(
      book.opfPath,
      book.opf,
      book.entries,
      file.name,
    );
    const id = nextUniqueManifestId(book.opf, file.name);

    const nextEntries = new Map(book.entries);
    nextEntries.set(archivePath, bytes);
    const nextManifest = [
      ...book.opf.manifest,
      { id, href, mediaType },
    ];
    setBook({
      ...book,
      entries: nextEntries,
      opf: { ...book.opf, manifest: nextManifest },
      dirty: true,
    });
    setSelectedImgPath(archivePath);
    setLog({
      kind: 'success',
      text: `Added image '${archivePath}' (manifest id: ${id}).`,
    });
  };

  const handleSetCover = (asset: ImageAsset) => {
    if (!book || asset.isOrphan) return;
    mutateBook((prev) => ({
      ...prev,
      opf: applyCoverId(prev.opf, asset.id, prefs.writeEpub2CoverMeta),
    }));
    setSelectedImgPath(asset.archivePath);
    setLog({
      kind: 'success',
      text: `Set '${asset.href}' as cover (${book.opf.version === '3.0' ? 'properties="cover-image"' : '<meta name="cover">'}${book.opf.version === '3.0' && prefs.writeEpub2CoverMeta ? ' + EPUB 2 fallback' : ''}).`,
    });
  };

  const confirmRemoveImage = () => {
    if (!book || !pendingRemove) return;
    const targetPath = pendingRemove.archivePath;
    const removedManifest = book.opf.manifest.find(
      (i) => resolveOpfHref(book.opfPath, i.href) === targetPath,
    );
    const nextEntries = new Map(book.entries);
    nextEntries.delete(targetPath);

    let nextOpf = book.opf;
    if (removedManifest) {
      nextOpf = clearCoverIfMatches(
        {
          ...nextOpf,
          manifest: nextOpf.manifest.filter((i) => i.id !== removedManifest.id),
        },
        removedManifest.id,
      );
    }
    setBook({
      ...book,
      entries: nextEntries,
      opf: nextOpf,
      dirty: true,
    });
    setPendingRemove(null);
    setLog({
      kind: 'warning',
      text: `Removed '${targetPath}' from EPUB archive.`,
    });
  };

  const executeSave = async (targetFileName: string) => {
    if (!book) return;
    try {
      const normalizedName = targetFileName.toLowerCase().endsWith('.epub')
        ? targetFileName
        : `${targetFileName}.epub`;
      const result = await exportMaxCompressedEpub(book, normalizedName, prefs);
      triggerDownload(result.blob, result.fileName);
      setBook((prev) =>
        prev
          ? {
              ...prev,
              fileName: result.fileName,
              originalSizeBytes: result.savedBytes,
              dirty: false,
            }
          : prev,
      );
      const sign = result.savingsPct >= 0 ? '−' : '+';
      setLog({
        kind: 'success',
        text: `Saved ${result.fileName} · ${formatBytes(result.originalBytes)} → ${formatBytes(result.savedBytes)} (${sign}${Math.abs(result.savingsPct).toFixed(1)}%) · DEFLATE level 9`,
      });
    } catch (err) {
      setLog({
        kind: 'error',
        text: `Save failed: ${err instanceof Error ? err.message : String(err)}`,
      });
    }
  };

  // Theme tokens matching Nuflow's src/app/theme.rs verbatim
  const frameClass = isDark
    ? 'bg-black text-white border-white'
    : 'bg-white text-black border-black';
  const dividerClass = isDark ? 'border-white/25' : 'border-black/20';
  const mutedClass = isDark ? 'text-neutral-300' : 'text-neutral-600';
  const inputClass = isDark
    ? 'bg-black text-white border-white focus:border-white focus:outline-none'
    : 'bg-white text-black border-black focus:border-black focus:outline-none';
  const secondaryBtn = isDark
    ? 'bg-black text-white border-white hover:bg-[#262626] disabled:text-neutral-500 disabled:border-neutral-700'
    : 'bg-white text-black border-black hover:bg-[#e8e8e8] disabled:text-neutral-400 disabled:border-neutral-300';
  const primaryBtn = isDark
    ? 'bg-white text-black border-white hover:bg-neutral-200 disabled:bg-neutral-800 disabled:text-neutral-500 disabled:border-neutral-700'
    : 'bg-black text-white border-black hover:bg-neutral-800 disabled:bg-neutral-200 disabled:text-neutral-500 disabled:border-neutral-300';

  const logColor =
    log.kind === 'error'
      ? isDark
        ? 'text-red-400'
        : 'text-red-700'
      : log.kind === 'warning'
        ? isDark
          ? 'text-amber-300'
          : 'text-amber-800'
        : log.kind === 'success'
          ? isDark
            ? 'text-green-300'
            : 'text-green-800'
          : mutedClass;

  // Derived Sigil metadata fields
  const titleMainEntry = book?.opf.metadata.find(
    (m) => m.kind === 'dc' && m.name === 'dc:title',
  );
  const titleSubEntry = book?.opf.metadata.find(
    (m) =>
      m.kind === 'dc' &&
      m.name === 'dc:title' &&
      m.uid !== titleMainEntry?.uid,
  );
  const creatorEntry = book?.opf.metadata.find(
    (m) => m.kind === 'dc' && m.name === 'dc:creator',
  );
  const creatorRole = creatorEntry?.attrs.id
    ? book?.opf.metadata.find(
        (m) =>
          m.kind === 'meta' &&
          m.attrs.property === 'role' &&
          m.attrs.refines === `#${creatorEntry.attrs.id}`,
      )?.value ??
      creatorEntry.attrs['opf:role'] ??
      'aut'
    : creatorEntry?.attrs['opf:role'] ?? 'aut';
  const creatorFileAs = creatorEntry?.attrs.id
    ? book?.opf.metadata.find(
        (m) =>
          m.kind === 'meta' &&
          m.attrs.property === 'file-as' &&
          m.attrs.refines === `#${creatorEntry.attrs.id}`,
      )?.value ??
      creatorEntry.attrs['opf:file-as'] ??
      ''
    : creatorEntry?.attrs['opf:file-as'] ?? '';
  const series = book ? getSeriesInfo(book.opf) : { name: '', position: '' };
  const subjectsCsv = book
    ? book.opf.metadata
        .filter((m) => m.kind === 'dc' && m.name === 'dc:subject')
        .map((m) => m.value)
        .join(', ')
    : '';
  const modifiedStamp = book ? getMetaProperty(book.opf, 'dcterms:modified') : '';

  const moveTag = (index: number, delta: number) => {
    if (!book) return;
    const target = index + delta;
    if (target < 0 || target >= book.opf.metadata.length) return;
    mutateBook((prev) => {
      const metadata = [...prev.opf.metadata];
      const [item] = metadata.splice(index, 1);
      metadata.splice(target, 0, item);
      return { ...prev, opf: { ...prev.opf, metadata } };
    });
  };

  return (
    <div className="space-y-6">
      <input
        ref={epubInputRef}
        type="file"
        accept=".epub,application/epub+zip"
        className="hidden"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) void handleOpenFile(f);
          e.target.value = '';
        }}
      />
      <input
        ref={imageInputRef}
        type="file"
        accept="image/png,image/jpeg,image/webp,image/gif,image/svg+xml"
        className="hidden"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) void handleAddImage(f);
          e.target.value = '';
        }}
      />

      {/* Authentic Nuflow Monochrome E-Ink Desktop Window Frame */}
      <section
        onDragOver={(e) => {
          e.preventDefault();
          setIsDragging(true);
        }}
        onDragLeave={() => setIsDragging(false)}
        onDrop={handleDrop}
        className={`border-[1.5px] rounded-none font-eink transition-colors ${frameClass} ${
          isDragging ? 'outline-2 outline-offset-2 outline-current' : ''
        }`}
      >
        {/* Native-Style Top Toolbar */}
        <div
          className={`px-4 py-3 border-b flex flex-wrap items-center justify-between gap-3 ${dividerClass}`}
        >
          <div className="flex items-center gap-3 min-w-0">
            <img
              src="/icon.png"
              alt="Nufolio icon"
              referrerPolicy="no-referrer"
              className="w-7 h-7 object-contain bg-white border border-current shrink-0"
            />
            <div className="min-w-0">
              <h1 className="text-sm font-bold leading-tight truncate">
                Nufolio - EPUB Metadata &amp; Cover Editor
              </h1>
              {book && (
                <p className={`text-[11px] font-mono tabular-nums truncate ${mutedClass}`}>
                  {book.fileName} · EPUB {book.opf.version} ·{' '}
                  {formatBytes(book.originalSizeBytes)}
                  {book.dirty ? ' · Unsaved changes' : ''}
                </p>
              )}
            </div>
          </div>

          <div className="flex items-center gap-2 flex-wrap">
            <button
              type="button"
              onClick={() => epubInputRef.current?.click()}
              className={`inline-flex items-center gap-1.5 px-3 py-1.5 text-xs border rounded-none transition-colors cursor-pointer whitespace-nowrap ${secondaryBtn}`}
            >
              <FolderOpen className="w-3.5 h-3.5" />
              <span>Open EPUB</span>
            </button>

            <button
              type="button"
              disabled={!book}
              onClick={() => book && void executeSave(book.fileName)}
              className={`inline-flex items-center gap-1.5 px-3 py-1.5 text-xs font-bold border rounded-none transition-colors cursor-pointer whitespace-nowrap ${primaryBtn}`}
            >
              <Save className="w-3.5 h-3.5" />
              <span>Save</span>
            </button>

            <button
              type="button"
              disabled={!book}
              onClick={() => {
                if (!book) return;
                setSaveAsName(book.fileName);
                setShowSaveAs(true);
              }}
              className={`inline-flex items-center gap-1.5 px-3 py-1.5 text-xs border rounded-none transition-colors cursor-pointer whitespace-nowrap ${secondaryBtn}`}
            >
              <Upload className="w-3.5 h-3.5 rotate-180" />
              <span>Save As</span>
            </button>

            <button
              type="button"
              onClick={() => {
                const next: Prefs = { ...prefs, theme: isDark ? 'light' : 'dark' };
                setPrefs(next);
                savePrefs(next);
              }}
              title="Toggle Paper (Light) / Inverted (Dark)"
              aria-label="Toggle E-Ink theme"
              className={`p-1.5 border rounded-none transition-colors cursor-pointer ${secondaryBtn}`}
            >
              {isDark ? <Sun className="w-3.5 h-3.5" /> : <Moon className="w-3.5 h-3.5" />}
            </button>

            <button
              type="button"
              onClick={() => setShowSettings(true)}
              className={`inline-flex items-center gap-1.5 px-3 py-1.5 text-xs border rounded-none transition-colors cursor-pointer whitespace-nowrap ${secondaryBtn}`}
            >
              <Settings className="w-3.5 h-3.5" />
              <span>{tr.btn_settings}</span>
            </button>

            <button
              type="button"
              onClick={() => setShowAbout(true)}
              className={`inline-flex items-center gap-1.5 px-3 py-1.5 text-xs border rounded-none transition-colors cursor-pointer whitespace-nowrap ${secondaryBtn}`}
            >
              <Info className="w-3.5 h-3.5" />
              <span>{tr.btn_about}</span>
            </button>
          </div>
        </div>

        {/* Main Workspace Body */}
        <div className="p-4">
          {loadingSample ? (
            <div className="min-h-[460px] flex items-center justify-center text-xs font-mono">
              Loading sample EPUB…
            </div>
          ) : !book ? (
            <div
              className={`min-h-[460px] border border-dashed flex flex-col items-center justify-center text-center p-8 ${
                isDark ? 'border-white' : 'border-black'
              }`}
            >
              <BookOpen className="w-8 h-8 mb-3" />
              <h2 className="text-base font-bold">Drop a single EPUB file here</h2>
              <p className={`text-xs max-w-md mt-1.5 leading-relaxed ${mutedClass}`}>
                Edit EPUB 2 &amp; 3 metadata in Sigil format, preview and replace cover artwork,
                add or delete embedded images, and save at maximum DEFLATE level 9 compression.
              </p>
              <div className="flex items-center gap-3 mt-5">
                <button
                  type="button"
                  onClick={() => epubInputRef.current?.click()}
                  className={`inline-flex items-center gap-2 px-4 py-2 text-xs font-bold border rounded-none cursor-pointer transition-colors ${primaryBtn}`}
                >
                  <FolderOpen className="w-3.5 h-3.5" />
                  <span>Open EPUB…</span>
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    const sample = await createSampleEpubBook();
                    setBook(sample);
                    setLog({
                      kind: 'info',
                      text: `Loaded sample ${sample.fileName} · EPUB ${sample.opf.version}`,
                    });
                  }}
                  className={`inline-flex items-center gap-2 px-4 py-2 text-xs border rounded-none cursor-pointer transition-colors ${secondaryBtn}`}
                >
                  <span>Load Sample EPUB</span>
                </button>
              </div>
            </div>
          ) : (
            <div className="grid grid-cols-1 lg:grid-cols-[400px_1fr] gap-4 items-stretch">
              {/* LEFT PANEL: Cover Preview & Embedded Image Manager */}
              <div
                className={`border p-4 flex flex-col min-w-0 ${
                  isDark ? 'border-white' : 'border-black'
                }`}
              >
                <div className="flex items-center justify-between gap-2 pb-2.5 border-b border-current/20">
                  <h2 className="text-sm font-bold">Cover Preview &amp; Images</h2>
                  <button
                    type="button"
                    onClick={() => imageInputRef.current?.click()}
                    className={`inline-flex items-center gap-1.5 px-2.5 py-1 text-xs border rounded-none cursor-pointer transition-colors whitespace-nowrap ${secondaryBtn}`}
                  >
                    <ImagePlus className="w-3.5 h-3.5" />
                    <span>Add Image</span>
                  </button>
                </div>

                {/* Primary Cover Preview */}
                <div className="py-4 flex flex-col items-center">
                  {selectedImage ? (
                    <>
                      <div
                        className={`w-full max-w-[260px] aspect-[3/4] border flex items-center justify-center overflow-hidden ${
                          isDark ? 'border-white bg-neutral-950' : 'border-black bg-neutral-50'
                        }`}
                      >
                        <img
                          src={selectedImage.objectUrl}
                          alt={selectedImage.href}
                          referrerPolicy="no-referrer"
                          className="w-full h-full object-contain"
                        />
                      </div>
                      <div
                        className={`mt-2.5 text-center font-mono text-[11px] tabular-nums space-y-0.5 ${mutedClass}`}
                      >
                        <p className="font-bold">
                          {selectedImage.isCover
                            ? 'Active Cover'
                            : selectedImage.isOrphan
                              ? 'Orphan Image (not in manifest)'
                              : 'Embedded Image'}
                          {' · '}
                          {selectedImage.width && selectedImage.height
                            ? `${selectedImage.width}×${selectedImage.height} px`
                            : 'vector/unknown'}
                        </p>
                        <p className="break-all">
                          {selectedImage.archivePath} · {formatBytes(selectedImage.sizeBytes)}
                        </p>
                      </div>
                    </>
                  ) : (
                    <div
                      className={`w-full max-w-[260px] aspect-[3/4] border border-dashed flex flex-col items-center justify-center p-4 text-center text-xs ${mutedClass} ${
                        isDark ? 'border-white/50' : 'border-black/40'
                      }`}
                    >
                      <BookOpen className="w-6 h-6 mb-2" />
                      <span>No image files inside this EPUB. Click Add Image to import one.</span>
                    </div>
                  )}
                </div>

                {/* All Embedded Images List */}
                <div className="mt-auto pt-3 border-t border-current/20">
                  <div className="flex items-center justify-between text-xs mb-2">
                    <span className="font-bold">All Images in EPUB</span>
                    <span className={`font-mono tabular-nums ${mutedClass}`}>
                      {images.length} total
                    </span>
                  </div>
                  <div className="space-y-1.5 max-h-[210px] overflow-y-auto pr-0.5">
                    {images.map((asset) => {
                      const active = selectedImage?.archivePath === asset.archivePath;
                      return (
                        <div
                          key={asset.archivePath}
                          onClick={() => setSelectedImgPath(asset.archivePath)}
                          className={`p-2 border flex items-center gap-2.5 cursor-pointer transition-colors ${
                            active
                              ? isDark
                                ? 'bg-white text-black border-white'
                                : 'bg-black text-white border-black'
                              : isDark
                                ? 'border-white/30 hover:border-white'
                                : 'border-black/25 hover:border-black'
                          }`}
                        >
                          <img
                            src={asset.objectUrl}
                            alt={asset.href}
                            referrerPolicy="no-referrer"
                            className="w-8 h-10 object-cover border border-current shrink-0 bg-white"
                          />
                          <div className="min-w-0 flex-1">
                            <p className="font-mono text-[11px] font-bold truncate">
                              {asset.href.split('/').pop()}
                            </p>
                            <p
                              className={`text-[10px] font-mono tabular-nums truncate ${
                                active
                                  ? isDark
                                    ? 'text-neutral-700'
                                    : 'text-neutral-300'
                                  : mutedClass
                              }`}
                            >
                              {asset.isCover ? 'Cover · ' : ''}
                              {formatBytes(asset.sizeBytes)}
                              {asset.xhtmlRefs > 0 ? ` · ${asset.xhtmlRefs} ref` : ''}
                            </p>
                          </div>
                          <div
                            className="flex items-center gap-1 shrink-0"
                            onClick={(e) => e.stopPropagation()}
                          >
                            {!asset.isCover && !asset.isOrphan && (
                              <button
                                type="button"
                                onClick={() => handleSetCover(asset)}
                                title="Set as Cover"
                                className={`px-2 py-1 text-[10px] font-bold border rounded-none cursor-pointer transition-colors whitespace-nowrap ${
                                  active
                                    ? isDark
                                      ? 'border-black text-black hover:bg-neutral-200'
                                      : 'border-white text-white hover:bg-neutral-800'
                                    : secondaryBtn
                                }`}
                              >
                                Set Cover
                              </button>
                            )}
                            {asset.isCover && (
                              <Check className="w-3.5 h-3.5 mr-1" aria-label="Active cover" />
                            )}
                            <button
                              type="button"
                              onClick={() => setPendingRemove(asset)}
                              title="Remove image from EPUB"
                              aria-label={`Remove ${asset.href}`}
                              className={`p-1 border rounded-none cursor-pointer transition-colors ${
                                active
                                  ? isDark
                                    ? 'border-black text-black hover:bg-neutral-200'
                                    : 'border-white text-white hover:bg-neutral-800'
                                  : secondaryBtn
                              }`}
                            >
                              <Trash2 className="w-3 h-3" />
                            </button>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                </div>
              </div>

              {/* RIGHT PANEL: Sigil-Style EPUB 2 & 3 Metadata Editor */}
              <div
                className={`border p-4 flex flex-col min-w-0 ${
                  isDark ? 'border-white' : 'border-black'
                }`}
              >
                <div className="flex flex-wrap items-center justify-between gap-2 pb-2.5 border-b border-current/20">
                  <div className="flex items-center gap-1">
                    {(
                      [
                        ['metadata', 'Metadata'],
                        ['tags', `All Tags (${book.opf.metadata.length})`],
                        ['xml', 'OPF XML'],
                      ] as const
                    ).map(([id, label]) => (
                      <button
                        key={id}
                        type="button"
                        onClick={() => setActiveTab(id)}
                        className={`px-3 py-1 text-xs border rounded-none transition-colors cursor-pointer whitespace-nowrap ${
                          activeTab === id ? primaryBtn + ' font-bold' : secondaryBtn
                        }`}
                      >
                        {label}
                      </button>
                    ))}
                  </div>

                  <button
                    type="button"
                    onClick={() => setBook(null)}
                    className={`text-xs underline-offset-2 hover:underline cursor-pointer ${mutedClass}`}
                  >
                    Close Book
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
                            mutateBook((prev) => ({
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
                            mutateBook((prev) => {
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
                            mutateBook((prev) => ({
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
                          onChange={(e) => {
                            const role = e.target.value;
                            mutateBook((prev) => {
                              const c = prev.opf.metadata.find(
                                (m) => m.kind === 'dc' && m.name === 'dc:creator',
                              );
                              if (!c) return prev;
                              if (prev.opf.version === '2.0') {
                                return {
                                  ...prev,
                                  opf: {
                                    ...prev.opf,
                                    metadata: prev.opf.metadata.map((m) =>
                                      m.uid === c.uid
                                        ? { ...m, attrs: { ...m.attrs, 'opf:role': role } }
                                        : m,
                                    ),
                                  },
                                };
                              }
                              const id = c.attrs.id || 'creator-1';
                              const withId = c.attrs.id
                                ? prev.opf
                                : {
                                    ...prev.opf,
                                    metadata: prev.opf.metadata.map((m) =>
                                      m.uid === c.uid
                                        ? { ...m, attrs: { ...m.attrs, id } }
                                        : m,
                                    ),
                                  };
                              return {
                                ...prev,
                                opf: setMetaProperty(withId, 'role', role, `#${id}`),
                              };
                            });
                          }}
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
                          onChange={(e) => {
                            const val = e.target.value;
                            mutateBook((prev) => {
                              const c = prev.opf.metadata.find(
                                (m) => m.kind === 'dc' && m.name === 'dc:creator',
                              );
                              if (!c) return prev;
                              const id = c.attrs.id || 'creator-1';
                              return {
                                ...prev,
                                opf: setMetaProperty(prev.opf, 'file-as', val, `#${id}`),
                              };
                            });
                          }}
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
                            mutateBook((prev) => ({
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
                            mutateBook((prev) => ({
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
                            mutateBook((prev) => ({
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
                            mutateBook((prev) => ({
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
                            mutateBook((prev) => ({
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
                          Series / Collection ({book.opf.version === '3.0' ? 'belongs-to-collection' : 'calibre:series'})
                        </span>
                        <input
                          type="text"
                          value={series.name}
                          onChange={(e) =>
                            mutateBook((prev) => ({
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
                            mutateBook((prev) => ({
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
                          mutateBook((prev) => {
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
                          mutateBook((prev) => ({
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
                        <span>
                          dcterms:modified: {modifiedStamp || 'Not set'}
                        </span>
                        <span>
                          {prefs.autoUpdateModified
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
                          mutateBook((prev) => ({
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
                          mutateBook((prev) => ({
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
                        const isContentAttr =
                          entry.kind === 'meta' && 'content' in entry.attrs;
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
                                mutateBook((prev) => ({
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
                                  mutateBook((prev) => ({
                                    ...prev,
                                    opf: {
                                      ...prev.opf,
                                      metadata: prev.opf.metadata.filter(
                                        (m) => m.uid !== entry.uid,
                                      ),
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
                        isDark ? 'border-white/30 bg-black text-white' : 'border-black/25 bg-neutral-50 text-black'
                      }`}
                    >
                      <code>{opfXml}</code>
                    </pre>
                  </div>
                )}
              </div>
            </div>
          )}
        </div>

        {/* Bottom Compact Status Console (matching Nuflow src/app/console.rs) */}
        <div
          className={`px-4 py-2 border-t text-[11px] font-mono tabular-nums flex flex-wrap items-center justify-between gap-2 ${dividerClass}`}
        >
          <span className={logColor}>{log.text}</span>
          <span className={mutedClass}>
            Theme: {isDark ? 'Inverted (Dark)' : 'Paper (Light)'} · OCF ZIP DEFLATE-9
          </span>
        </div>
      </section>

      {/* Asset Showcase Strip: Custom Newfoundland Dog Icon & DMG Background */}
      <section className="grid grid-cols-1 md:grid-cols-3 gap-4 font-eink">
        <div className="border border-black bg-white p-4 flex items-center gap-4">
          <img
            src="/icon.png"
            alt="Nufolio Light icon"
            referrerPolicy="no-referrer"
            className="w-20 h-20 border border-black object-contain bg-white shrink-0"
          />
          <div className="min-w-0">
            <h3 className="text-xs font-bold">Nufolio App Icon</h3>
            <p className="text-[11px] text-neutral-600 mt-1 leading-relaxed">
              512×512 monochrome line-art Newfoundland dog aligning a hardcover book cover.
            </p>
            <p className="text-[10px] font-mono text-neutral-500 mt-1">
              PNG · .icns · 7-res .ico
            </p>
          </div>
        </div>

        <div className="border border-black bg-white p-4 flex items-center gap-4">
          <div className="w-28 h-20 border border-black overflow-hidden bg-white shrink-0 flex items-center justify-center">
            <img
              src="/src/assets/images/nufolio_dmg_bg_1797763896444.jpg"
              alt="macOS DMG installer background"
              referrerPolicy="no-referrer"
              className="w-full h-full object-cover"
            />
          </div>
          <div className="min-w-0">
            <h3 className="text-xs font-bold">3 macOS DMGs + Windows</h3>
            <p className="text-[11px] text-neutral-600 mt-1 leading-relaxed">
              Universal, Apple Silicon (arm64), and Intel (x86_64) DMGs plus Windows x64 Setup &amp; Portable.
            </p>
          </div>
        </div>

        <div className="border border-black bg-white p-4 flex flex-col justify-center">
          <h3 className="text-xs font-bold">Typography &amp; Icons</h3>
          <p className="text-[11px] text-neutral-600 mt-1 leading-relaxed">
            Matches Nuflow verbatim: <span className="font-bold">Bitter Pro</span> slab-serif, DejaVu Sans fallback, monospace XML/metrics, and Lucide monochrome icons.
          </p>
        </div>
      </section>

      {/* Modals */}
      <SettingsModal
        open={showSettings}
        prefs={prefs}
        onChange={(next) => {
          setPrefs(next);
          savePrefs(next);
        }}
        onSaveDefault={() => {
          savePrefs(prefs);
          setLog({ kind: 'success', text: tr.msg_saved_defaults });
        }}
        onClose={() => setShowSettings(false)}
      />

      <AboutModal
        open={showAbout}
        onClose={() => setShowAbout(false)}
        isDark={isDark}
        lang={prefs.language}
      />

      {/* Save As Modal */}
      {showSaveAs && book && (
        <div
          className="fixed inset-0 z-50 bg-black/50 flex items-center justify-center p-4"
          onClick={() => setShowSaveAs(false)}
        >
          <div
            className={`border-[1.5px] max-w-md w-full p-5 font-eink ${frameClass}`}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-center justify-between pb-3 border-b border-current/20">
              <h2 className="text-sm font-bold">Save As…</h2>
              <button
                type="button"
                onClick={() => setShowSaveAs(false)}
                className={`p-1 border rounded-none cursor-pointer ${secondaryBtn}`}
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <label className="block space-y-1.5 py-4">
              <span className="text-xs font-bold">Target EPUB Filename</span>
              <input
                type="text"
                value={saveAsName}
                onChange={(e) => setSaveAsName(e.target.value)}
                className={`w-full px-3 py-2 text-xs font-mono border rounded-none ${inputClass}`}
              />
            </label>
            <div className="flex items-center justify-end gap-2">
              <button
                type="button"
                onClick={() => setShowSaveAs(false)}
                className={`px-4 py-1.5 text-xs border rounded-none cursor-pointer ${secondaryBtn}`}
              >
                Cancel
              </button>
              <button
                type="button"
                onClick={() => {
                  const target = saveAsName.trim() || book.fileName;
                  setShowSaveAs(false);
                  void executeSave(target);
                }}
                className={`px-4 py-1.5 text-xs font-bold border rounded-none cursor-pointer ${primaryBtn}`}
              >
                Save Copy
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Remove Image Confirmation Modal */}
      {pendingRemove && (
        <div
          className="fixed inset-0 z-50 bg-black/50 flex items-center justify-center p-4"
          onClick={() => setPendingRemove(null)}
        >
          <div
            className={`border-[1.5px] max-w-md w-full p-5 font-eink ${frameClass}`}
            onClick={(e) => e.stopPropagation()}
          >
            <h2 className="text-sm font-bold pb-2.5 border-b border-current/20">
              Remove Image from EPUB
            </h2>
            <p className="text-xs mt-3 leading-relaxed">
              Remove <span className="font-mono font-bold">{pendingRemove.archivePath}</span>{' '}
              from this EPUB archive?
            </p>
            {pendingRemove.isCover && (
              <p className="text-xs mt-2 font-bold">
                This is the active cover image. Cover pointers will be cleared cleanly.
              </p>
            )}
            {pendingRemove.xhtmlRefs > 0 && (
              <p className="text-xs mt-2 text-red-700 dark:text-red-400">
                Warning: {pendingRemove.xhtmlRefs} XHTML file(s) currently reference this image.
              </p>
            )}
            <div className="flex items-center justify-end gap-2 mt-5">
              <button
                type="button"
                onClick={() => setPendingRemove(null)}
                className={`px-4 py-1.5 text-xs border rounded-none cursor-pointer ${secondaryBtn}`}
              >
                Cancel
              </button>
              <button
                type="button"
                onClick={confirmRemoveImage}
                className={`px-4 py-1.5 text-xs font-bold border rounded-none cursor-pointer ${primaryBtn}`}
              >
                Remove Image
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
