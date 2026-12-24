import {
  BookOpen,
  FolderOpen,
  Info,
  Moon,
  Save,
  Settings,
  Sun,
  Upload,
} from 'lucide-react';
import { type DragEvent, useEffect, useMemo, useRef, useState } from 'react';
import { AboutModal } from './AboutModal';
import { CoverPanel } from './CoverPanel';
import { RemoveImageModal, SaveAsModal, UnsavedChangesModal } from './EditorModals';
import { type EditorTab, MetadataPanel } from './MetadataPanel';
import { SettingsModal } from './SettingsModal';
import {
  type EpubBook,
  type ImageAsset,
  type Prefs,
  applyCoverId,
  buildImageInventory,
  clearCoverIfMatches,
  createSampleEpubBook,
  exportMaxCompressedEpub,
  formatBytes,
  loadPrefs,
  mimeForImageName,
  nextUniqueImageLocation,
  nextUniqueManifestId,
  openEpubFile,
  resolveOpfHref,
  savePrefs,
  serializeOpfXml,
  validateImageBytes,
} from './epubEngine';
import { getTranslations } from './i18n';
import { getEInkTokens } from './themeTokens';

type LogKind = 'info' | 'success' | 'warning' | 'error';

interface LogMessage {
  kind: LogKind;
  text: string;
}

type PendingBookAction =
  | { kind: 'open-file'; file: File }
  | { kind: 'pick-open' }
  | { kind: 'close' }
  | { kind: 'load-sample' };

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
  const [pendingAction, setPendingAction] = useState<PendingBookAction | null>(null);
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
  const tokens = useMemo(() => getEInkTokens(isDark), [isDark]);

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

  const executePendingAction = async (action: PendingBookAction) => {
    switch (action.kind) {
      case 'open-file':
        await handleOpenFile(action.file);
        break;
      case 'pick-open':
        epubInputRef.current?.click();
        break;
      case 'close':
        setBook(null);
        setLog({ kind: 'info', text: 'Closed current EPUB.' });
        break;
      case 'load-sample': {
        const sample = await createSampleEpubBook();
        setBook(sample);
        setActiveTab('metadata');
        setLog({
          kind: 'info',
          text: `Loaded sample ${sample.fileName} · EPUB ${sample.opf.version}`,
        });
        break;
      }
    }
  };

  const requestBookAction = (action: PendingBookAction) => {
    if (book?.dirty) {
      setPendingAction(action);
    } else {
      void executePendingAction(action);
    }
  };

  const handleDrop = (e: DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    setIsDragging(false);
    const file = e.dataTransfer.files?.[0];
    if (file) requestBookAction({ kind: 'open-file', file });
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
    if (file.size === 0) {
      setLog({
        kind: 'error',
        text: `Cannot add empty image file "${file.name}".`,
      });
      return;
    }
    const bytes = new Uint8Array(await file.arrayBuffer());
    const validationErr = validateImageBytes(file.name, mediaType, bytes);
    if (validationErr) {
      setLog({ kind: 'error', text: validationErr });
      return;
    }
    const { href, archivePath } = nextUniqueImageLocation(
      book.opfPath,
      book.opf,
      book.entries,
      file.name,
    );
    const id = nextUniqueManifestId(book.opf, file.name);

    const nextEntries = new Map(book.entries);
    nextEntries.set(archivePath, bytes);
    const nextManifest = [...book.opf.manifest, { id, href, mediaType }];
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

  const executeSave = async (targetFileName: string): Promise<boolean> => {
    if (!book) return false;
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
              opf: result.opf,
              dirty: false,
            }
          : prev,
      );
      const sign = result.savingsPct >= 0 ? '−' : '+';
      setLog({
        kind: 'success',
        text: `Saved ${result.fileName} · ${formatBytes(result.originalBytes)} → ${formatBytes(result.savedBytes)} (${sign}${Math.abs(result.savingsPct).toFixed(1)}%) · DEFLATE level 9`,
      });
      return true;
    } catch (err) {
      setLog({
        kind: 'error',
        text: `Save failed: ${err instanceof Error ? err.message : String(err)}`,
      });
      return false;
    }
  };

  const { frameClass, dividerClass, mutedClass, secondaryBtn, primaryBtn } = tokens;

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
        accept="image/png,image/jpeg,image/webp,image/gif,image/svg+xml,image/avif"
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
                  {book.dirty ? ` · ${tr.label_unsaved}` : ''}
                </p>
              )}
            </div>
          </div>

          <div className="flex items-center gap-2 flex-wrap">
            <button
              type="button"
              onClick={() => requestBookAction({ kind: 'pick-open' })}
              className={`inline-flex items-center gap-1.5 px-3 py-1.5 text-xs border rounded-none transition-colors cursor-pointer whitespace-nowrap ${secondaryBtn}`}
            >
              <FolderOpen className="w-3.5 h-3.5" />
              <span>{tr.btn_open_epub}</span>
            </button>

            <button
              type="button"
              disabled={!book}
              onClick={() => book && void executeSave(book.fileName)}
              className={`inline-flex items-center gap-1.5 px-3 py-1.5 text-xs font-bold border rounded-none transition-colors cursor-pointer whitespace-nowrap ${primaryBtn}`}
            >
              <Save className="w-3.5 h-3.5" />
              <span>{tr.btn_save}</span>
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
              <span>{tr.btn_save_as}</span>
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
              className={`min-h-[460px] border border-dashed flex flex-col items-center justify-center text-center p-8 ${tokens.panelBorder}`}
            >
              <BookOpen className="w-8 h-8 mb-3" />
              <h2 className="text-base font-bold">{tr.heading_drop_epub}</h2>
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
                  <span>{tr.btn_open_epub}…</span>
                </button>
                <button
                  type="button"
                  onClick={() => void executePendingAction({ kind: 'load-sample' })}
                  className={`inline-flex items-center gap-2 px-4 py-2 text-xs border rounded-none cursor-pointer transition-colors ${secondaryBtn}`}
                >
                  <span>Load Sample EPUB</span>
                </button>
              </div>
            </div>
          ) : (
            <div className="grid grid-cols-1 lg:grid-cols-[400px_1fr] gap-4 items-stretch">
              <CoverPanel
                images={images}
                selectedImage={selectedImage}
                tokens={tokens}
                tr={tr}
                onSelectImage={setSelectedImgPath}
                onAddImageClick={() => imageInputRef.current?.click()}
                onSetCover={handleSetCover}
                onRequestRemove={setPendingRemove}
              />

              <MetadataPanel
                book={book}
                activeTab={activeTab}
                autoUpdateModified={prefs.autoUpdateModified}
                opfXml={opfXml}
                tokens={tokens}
                tr={tr}
                onTabChange={setActiveTab}
                onMutateBook={mutateBook}
                onCloseBook={() => requestBookAction({ kind: 'close' })}
              />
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

      <SaveAsModal
        open={showSaveAs}
        book={book}
        fileName={saveAsName}
        tokens={tokens}
        tr={tr}
        onFileNameChange={setSaveAsName}
        onCancel={() => setShowSaveAs(false)}
        onConfirm={(target) => {
          setShowSaveAs(false);
          void executeSave(target);
        }}
      />

      <RemoveImageModal
        asset={pendingRemove}
        tokens={tokens}
        tr={tr}
        onCancel={() => setPendingRemove(null)}
        onConfirm={confirmRemoveImage}
      />

      <UnsavedChangesModal
        open={pendingAction !== null}
        tokens={tokens}
        tr={tr}
        onCancel={() => setPendingAction(null)}
        onDiscard={() => {
          const action = pendingAction;
          setPendingAction(null);
          if (action) void executePendingAction(action);
        }}
        onSaveAndContinue={() => {
          const action = pendingAction;
          if (!action || !book) return;
          void executeSave(book.fileName).then((ok) => {
            if (ok) {
              setPendingAction(null);
              void executePendingAction(action);
            }
          });
        }}
      />
    </div>
  );
}
