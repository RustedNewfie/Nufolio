import {
  BookOpen,
  Check,
  FolderOpen,
  Moon,
  Save,
  Sun,
  Undo2,
  Upload,
} from 'lucide-react';
import { type DragEvent, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { CoverPanel } from './CoverPanel';
import {
  RemoveImageModal,
  SaveAsModal,
  SavingProgressModal,
  UnsavedChangesModal,
  ValidationSaveModal,
} from './EditorModals';
import {
  applyCoalescedMutation,
  resolveEditorShortcut,
  shouldAcceptDrop,
} from './editorHelpers';
import { type EditorTab, MetadataPanel } from './MetadataPanel';
import { triggerBlobDownload } from './download';
import {
  type EpubBook,
  type ImageAsset,
  MAX_ARCHIVE_ENTRIES,
  MAX_ENTRY_UNCOMPRESSED_BYTES,
  MAX_TOTAL_UNCOMPRESSED_BYTES,
  type Prefs,
  applyCoverId,
  buildImageInventory,
  clearCoverIfMatches,
  createSampleEpubBook,
  exportMaxCompressedEpub,
  extractDocumentReferences,
  formatBytes,
  getActiveCoverId,
  isReferencingDoc,
  mimeForImageName,
  nextUniqueImageLocation,
  nextUniqueManifestId,
  openEpubFile,
  promoteOrphanImage,
  resolveOpfHref,
  serializeOpfXml,
  validateImageBytes,
  validateOpf,
} from './epubEngine';
import { fillTemplate, getPreviewUiText, getTranslations } from './i18n';
import { getEInkTokens } from './themeTokens';

type LogKind = 'info' | 'success' | 'warning' | 'error';

interface LogMessage {
  id: number;
  kind: LogKind;
  text: string;
}

type PendingBookAction =
  | { kind: 'open-file'; file: File }
  | { kind: 'pick-open' }
  | { kind: 'close' }
  | { kind: 'load-sample' };

interface EInkEditorPreviewProps {
  prefs: Prefs;
  onPrefsChange: (next: Prefs) => void;
  externalNotice?: { id: number; kind?: LogKind; text: string } | null;
  globalModalOpen?: boolean;
}

const MAX_UNDO_STEPS = 30;

export function EInkEditorPreview({
  prefs,
  onPrefsChange,
  externalNotice,
  globalModalOpen = false,
}: EInkEditorPreviewProps) {
  const [docState, setDocState] = useState<{ book: EpubBook | null; history: EpubBook[] }>({
    book: null,
    history: [],
  });
  const book = docState.book;
  const undoStack = docState.history;
  const [images, setImages] = useState<ImageAsset[]>([]);
  const [selectedImgPath, setSelectedImgPath] = useState<string | null>(null);
  const [activeTab, setActiveTab] = useState<EditorTab>('metadata');
  const [showSaveAs, setShowSaveAs] = useState(false);
  const [saveAsName, setSaveAsName] = useState('');
  const [pendingRemove, setPendingRemove] = useState<ImageAsset | null>(null);
  const [pendingAction, setPendingAction] = useState<PendingBookAction | null>(null);
  const [pendingValidationSave, setPendingValidationSave] = useState<string | null>(null);
  const [isDragging, setIsDragging] = useState(false);
  const [loadingSample, setLoadingSample] = useState(true);
  const [saving, setSaving] = useState(false);
  const [saveCancelling, setSaveCancelling] = useState(false);
  const [savePct, setSavePct] = useState(0);
  const [justSaved, setJustSaved] = useState(false);
  const [log, setLog] = useState<LogMessage | null>(null);

  const epubInputRef = useRef<HTMLInputElement | null>(null);
  const imageInputRef = useRef<HTMLInputElement | null>(null);
  const prevUrlsRef = useRef<string[]>([]);
  const dragDepthRef = useRef(0);
  const logSeqRef = useRef(1);
  const justSavedTimerRef = useRef<number | null>(null);
  const editCoalesceKeyRef = useRef<string | null>(null);
  const saveCancelRef = useRef(false);
  const saveEpochRef = useRef(0);
  const lastInventoryStructRef = useRef<{
    entries: Map<string, Uint8Array> | null;
    opfPath: string;
    manifestSig: string;
  }>({ entries: null, opfPath: '', manifestSig: '' });

  const pushLog = useCallback((kind: LogKind, text: string) => {
    setLog({ id: logSeqRef.current++, kind, text });
  }, []);

  const isDark = prefs.theme === 'dark';
  const tr = getTranslations(prefs.language);
  const ui = getPreviewUiText(prefs.language);
  const trRef = useRef(tr);
  trRef.current = tr;
  const uiRef = useRef(ui);
  uiRef.current = ui;
  const tokens = useMemo(() => getEInkTokens(isDark), [isDark]);

  useEffect(() => {
    if (externalNotice) {
      pushLog(externalNotice.kind ?? 'success', externalNotice.text);
    }
  }, [externalNotice, pushLog]);

  // Load sample EPUB on first render so cover preview and editor are immediately usable
  useEffect(() => {
    let active = true;
    createSampleEpubBook()
      .then((sample) => {
        if (!active) return;
        setDocState({ book: sample, history: [] });
        pushLog(
          'info',
          `${sample.fileName} · EPUB ${sample.opf.version} · ${formatBytes(sample.originalSizeBytes)}`,
        );
      })
      .catch((err) => {
        if (!active) return;
        pushLog(
          'error',
          fillTemplate(trRef.current.log_open_failed, {
            err: err instanceof Error ? err.message : String(err),
          }),
        );
      })
      .finally(() => {
        if (active) setLoadingSample(false);
      });
    return () => {
      active = false;
    };
  }, [pushLog]);

  const activeCoverId = useMemo(() => (book ? getActiveCoverId(book.opf) : null), [book]);
  const manifestImageSig = useMemo(() => {
    if (!book) return '';
    return book.opf.manifest
      .filter((i) => i.mediaType.toLowerCase().startsWith('image/'))
      .map((i) => `${i.id}\0${i.href}\0${i.mediaType}`)
      .join('\n');
  }, [book]);

  // Rebuild image inventory & revoke stale object URLs only when entries,
  // opfPath, or image manifest entries actually change (AUD-05).
  useEffect(() => {
    let cancelled = false;
    if (!book) {
      lastInventoryStructRef.current = { entries: null, opfPath: '', manifestSig: '' };
      prevUrlsRef.current.forEach((u) => URL.revokeObjectURL(u));
      prevUrlsRef.current = [];
      setImages([]);
      setSelectedImgPath(null);
      return;
    }

    const prevStruct = lastInventoryStructRef.current;
    if (
      prevStruct.entries === book.entries &&
      prevStruct.opfPath === book.opfPath &&
      prevStruct.manifestSig === manifestImageSig
    ) {
      // Only cover metadata (or unrelated text fields) may have changed —
      // update isCover flags in-place without revoking or recreating Blob URLs.
      setImages((prev) => {
        const next = prev
          .map((asset) => {
            const isCover = !asset.isOrphan && asset.id === activeCoverId;
            return isCover === asset.isCover ? asset : { ...asset, isCover };
          })
          .sort((a, b) => Number(b.isCover) - Number(a.isCover) || a.archivePath.localeCompare(b.archivePath));
        const changed =
          next.length !== prev.length || next.some((item, idx) => item !== prev[idx]);
        return changed ? next : prev;
      });
      return;
    }

    lastInventoryStructRef.current = {
      entries: book.entries,
      opfPath: book.opfPath,
      manifestSig: manifestImageSig,
    };

    buildImageInventory(book)
      .then((inv) => {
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
      })
      .catch((err) => {
        if (cancelled) return;
        pushLog(
          'error',
          fillTemplate(uiRef.current.imageScanFailed, {
            err: err instanceof Error ? err.message : String(err),
          }),
        );
      });

    return () => {
      cancelled = true;
    };
  }, [book, book?.entries, book?.opfPath, manifestImageSig, activeCoverId, pushLog]);

  // Revoke remaining object URLs and pending timers on unmount (REV-01, AUD-20)
  useEffect(() => {
    return () => {
      prevUrlsRef.current.forEach((u) => URL.revokeObjectURL(u));
      prevUrlsRef.current = [];
      if (justSavedTimerRef.current !== null) {
        window.clearTimeout(justSavedTimerRef.current);
      }
    };
  }, []);

  const selectedImage = useMemo(
    () => images.find((i) => i.archivePath === selectedImgPath) ?? images[0] ?? null,
    [images, selectedImgPath],
  );

  const opfXml = useMemo(
    () => (book && activeTab === 'xml' ? serializeOpfXml(book.opf) : ''),
    [book, activeTab],
  );
  const validationIssues = useMemo(() => (book ? validateOpf(book, tr) : []), [book, tr]);

  const mutateBook = useCallback(
    (fn: (prev: EpubBook) => EpubBook, coalesceKey: string | null = null) => {
      saveEpochRef.current += 1;
      setDocState((prev) => {
        const result = applyCoalescedMutation(
          prev,
          fn,
          MAX_UNDO_STEPS,
          editCoalesceKeyRef.current,
          coalesceKey,
        );
        editCoalesceKeyRef.current = result.coalesceKey;
        return result.state;
      });
    },
    [],
  );

  const handleCoalesceReset = useCallback(() => {
    editCoalesceKeyRef.current = null;
  }, []);

  const handleUndo = useCallback(() => {
    if (saving || docState.history.length === 0) return;
    editCoalesceKeyRef.current = null;
    saveEpochRef.current += 1;
    setDocState((prev) => {
      if (prev.history.length === 0) return prev;
      const previous = prev.history[prev.history.length - 1];
      return {
        book: { ...previous, dirty: true },
        history: prev.history.slice(0, -1),
      };
    });
    pushLog('info', ui.revertedChange);
  }, [docState.history.length, pushLog, saving, ui.revertedChange]);

  const handleOpenFile = useCallback(
    async (file: File) => {
      if (!file.name.toLowerCase().endsWith('.epub')) {
        pushLog('error', ui.invalidEpubExt);
        return;
      }
      try {
        const opened = await openEpubFile(file);
        const imageCount = opened.opf.manifest.filter((m) =>
          m.mediaType.toLowerCase().startsWith('image/'),
        ).length;
        editCoalesceKeyRef.current = null;
        saveEpochRef.current += 1;
        setDocState({ book: opened, history: [] });
        setActiveTab('metadata');
        pushLog(
          'info',
          fillTemplate(tr.log_opened, {
            name: opened.fileName,
            version: `EPUB ${opened.opf.version}`,
            count: imageCount,
          }),
        );
      } catch (err) {
        pushLog(
          'error',
          fillTemplate(trRef.current.log_open_failed, {
            err: err instanceof Error ? err.message : String(err),
          }),
        );
      }
    },
    [pushLog, tr.log_open_failed, tr.log_opened, ui.invalidEpubExt],
  );

  const executePendingAction = useCallback(
    async (action: PendingBookAction) => {
      switch (action.kind) {
        case 'open-file':
          await handleOpenFile(action.file);
          break;
        case 'pick-open':
          epubInputRef.current?.click();
          break;
        case 'close':
          editCoalesceKeyRef.current = null;
          saveEpochRef.current += 1;
          setDocState({ book: null, history: [] });
          pushLog('info', tr.log_closed);
          break;
        case 'load-sample': {
          try {
            const sample = await createSampleEpubBook();
            const imageCount = sample.opf.manifest.filter((m) =>
              m.mediaType.toLowerCase().startsWith('image/'),
            ).length;
            editCoalesceKeyRef.current = null;
            saveEpochRef.current += 1;
            setDocState({ book: sample, history: [] });
            setActiveTab('metadata');
            pushLog(
              'info',
              fillTemplate(tr.log_opened, {
                name: sample.fileName,
                version: `EPUB ${sample.opf.version}`,
                count: imageCount,
              }),
            );
          } catch (err) {
            pushLog(
              'error',
              fillTemplate(tr.log_open_failed, {
                err: err instanceof Error ? err.message : String(err),
              }),
            );
          }
          break;
        }
      }
    },
    [handleOpenFile, pushLog, tr.log_closed, tr.log_open_failed, tr.log_opened],
  );

  const requestBookAction = useCallback(
    (action: PendingBookAction) => {
      if (book?.dirty) {
        setPendingAction(action);
      } else {
        void executePendingAction(action);
      }
    },
    [book?.dirty, executePendingAction],
  );

  const executeSaveForced = useCallback(
    async (targetFileName: string): Promise<boolean> => {
      if (!book) return false;
      const startEpoch = saveEpochRef.current;
      saveCancelRef.current = false;
      setSaveCancelling(false);
      setSaving(true);
      setSavePct(0);
      try {
        const normalizedName = targetFileName.toLowerCase().endsWith('.epub')
          ? targetFileName
          : `${targetFileName}.epub`;
        const result = await exportMaxCompressedEpub(book, normalizedName, prefs, (pct) => {
          if (!saveCancelRef.current) setSavePct(pct);
        });
        if (saveCancelRef.current) {
          pushLog('info', ui.savingCancelled);
          return false;
        }
        triggerBlobDownload(result.blob, result.fileName);
        editCoalesceKeyRef.current = null;
        setDocState((prev) => {
          if (!prev.book) return prev;
          // UX-01: never clobber edits if the document changed mid-flight.
          if (saveEpochRef.current !== startEpoch) {
            return prev;
          }
          return {
            ...prev,
            book: {
              ...prev.book,
              fileName: result.fileName,
              originalSizeBytes: result.savedBytes,
              opf: result.opf,
              dirty: false,
            },
          };
        });
        setJustSaved(true);
        if (justSavedTimerRef.current !== null) {
          window.clearTimeout(justSavedTimerRef.current);
        }
        justSavedTimerRef.current = window.setTimeout(() => {
          setJustSaved(false);
          justSavedTimerRef.current = null;
        }, 1600);
        const sign = result.savingsPct >= 0 ? '−' : '+';
        pushLog(
          'success',
          fillTemplate(tr.log_saved, {
            name: result.fileName,
            from: formatBytes(result.originalBytes),
            to: formatBytes(result.savedBytes),
            pct: `${sign}${Math.abs(result.savingsPct).toFixed(1)}`,
            level: 9,
          }),
        );
        return true;
      } catch (err) {
        if (saveCancelRef.current) {
          pushLog('info', ui.savingCancelled);
        } else {
          pushLog(
            'error',
            fillTemplate(tr.log_save_failed, {
              err: err instanceof Error ? err.message : String(err),
            }),
          );
        }
        return false;
      } finally {
        setSaving(false);
        setSaveCancelling(false);
        setSavePct(0);
      }
    },
    [book, prefs, pushLog, tr.log_save_failed, tr.log_saved, ui.savingCancelled],
  );

  const requestSave = useCallback(
    async (targetFileName: string): Promise<boolean> => {
      if (!book) return false;
      if (validationIssues.length > 0) {
        setPendingValidationSave(targetFileName);
        return false;
      }
      return executeSaveForced(targetFileName);
    },
    [book, validationIssues.length, executeSaveForced],
  );

  const anyModalOpen =
    globalModalOpen ||
    showSaveAs ||
    pendingRemove !== null ||
    pendingAction !== null ||
    pendingValidationSave !== null;

  // Keyboard shortcuts matching desktop app: Cmd/Ctrl+O open, S save, Shift+S save-as, Z undo
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const shortcut = resolveEditorShortcut({
        key: e.key,
        metaKey: e.metaKey,
        ctrlKey: e.ctrlKey,
        shiftKey: e.shiftKey,
        targetTagName: target?.tagName,
        isContentEditable: Boolean(target?.isContentEditable),
        hasBook: Boolean(book),
        hasUndo: undoStack.length > 0,
        saving,
        modalOpen: anyModalOpen,
      });
      if (!shortcut) return;
      e.preventDefault();
      if (shortcut === 'open') {
        requestBookAction({ kind: 'pick-open' });
      } else if (shortcut === 'save-as' && book) {
        setSaveAsName(book.fileName);
        setShowSaveAs(true);
      } else if (shortcut === 'save' && book) {
        void requestSave(book.fileName);
      } else if (shortcut === 'undo') {
        handleUndo();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [anyModalOpen, book, undoStack.length, handleUndo, requestBookAction, requestSave, saving]);

  const handleDrop = (e: DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    dragDepthRef.current = 0;
    setIsDragging(false);
    if (!shouldAcceptDrop(e.dataTransfer.types, saving, anyModalOpen)) return;
    const file = e.dataTransfer.files?.[0];
    if (file) requestBookAction({ kind: 'open-file', file });
  };

  const handleAddImage = async (file: File) => {
    if (!book) return;
    const mediaType = mimeForImageName(file.name);
    if (!mediaType) {
      pushLog('error', fillTemplate(tr.err_unsupported_image, { path: file.name }));
      return;
    }
    if (file.size === 0) {
      pushLog('error', fillTemplate(tr.err_empty_image, { path: file.name }));
      return;
    }
    if (file.size > MAX_ENTRY_UNCOMPRESSED_BYTES) {
      pushLog(
        'error',
        fillTemplate(tr.err_too_large, {
          detail: `${file.name} (${formatBytes(file.size)} > ${formatBytes(MAX_ENTRY_UNCOMPRESSED_BYTES)})`,
        }),
      );
      return;
    }
    if (book.entries.size >= MAX_ARCHIVE_ENTRIES) {
      pushLog(
        'error',
        fillTemplate(tr.err_too_large, {
          detail: `${book.entries.size} / ${MAX_ARCHIVE_ENTRIES}`,
        }),
      );
      return;
    }
    let currentTotal = 0;
    for (const entryBytes of book.entries.values()) {
      currentTotal += entryBytes.byteLength;
    }
    if (currentTotal + file.size > MAX_TOTAL_UNCOMPRESSED_BYTES) {
      pushLog(
        'error',
        fillTemplate(tr.err_too_large, {
          detail: `${file.name} (> ${formatBytes(MAX_TOTAL_UNCOMPRESSED_BYTES)})`,
        }),
      );
      return;
    }
    let bytes: Uint8Array;
    try {
      bytes = new Uint8Array(await file.arrayBuffer());
    } catch (err) {
      pushLog(
        'error',
        fillTemplate(tr.log_image_add_failed, {
          err: err instanceof Error ? err.message : String(err),
        }),
      );
      return;
    }
    const validationErr = validateImageBytes(file.name, mediaType, bytes);
    if (validationErr) {
      pushLog('error', fillTemplate(tr.err_image_rejected, { detail: validationErr }));
      return;
    }
    const { href, archivePath } = nextUniqueImageLocation(
      book.opfPath,
      book.opf,
      book.entries,
      file.name,
    );
    const id = nextUniqueManifestId(book.opf, file.name);

    mutateBook((prev) => {
      const nextEntries = new Map(prev.entries);
      nextEntries.set(archivePath, bytes);
      return {
        ...prev,
        entries: nextEntries,
        opf: { ...prev.opf, manifest: [...prev.opf.manifest, { id, href, mediaType }] },
      };
    });
    setSelectedImgPath(archivePath);
    pushLog('success', fillTemplate(tr.log_image_added, { id }));
  };

  const handleSetCover = (asset: ImageAsset) => {
    if (!book) return;
    if (asset.isOrphan) {
      try {
        const promoted = promoteOrphanImage(book, asset.archivePath, true, prefs.writeEpub2CoverMeta);
        mutateBook(() => promoted.book);
        setSelectedImgPath(asset.archivePath);
        pushLog('success', fillTemplate(tr.log_cover_set, { path: asset.archivePath }));
      } catch (err) {
        pushLog(
          'error',
          fillTemplate(tr.log_cover_set_failed, {
            err: err instanceof Error ? err.message : String(err),
          }),
        );
      }
      return;
    }
    mutateBook((prev) => ({
      ...prev,
      opf: applyCoverId(prev.opf, asset.id, prefs.writeEpub2CoverMeta),
    }));
    setSelectedImgPath(asset.archivePath);
    pushLog('success', fillTemplate(tr.log_cover_set, { path: asset.href }));
  };

  const confirmRemoveImage = () => {
    if (!book || !pendingRemove) return;
    const targetPath = pendingRemove.archivePath;
    const decoder = new TextDecoder();
    const danglingDocs: string[] = [];
    if (
      book.opf.guideRaw &&
      extractDocumentReferences(book.opfPath, book.opf.guideRaw).has(targetPath)
    ) {
      danglingDocs.push(book.opfPath);
    }
    for (const [p, bytes] of book.entries) {
      if (isReferencingDoc(p) && extractDocumentReferences(p, decoder.decode(bytes)).has(targetPath)) {
        danglingDocs.push(p);
      }
    }

    mutateBook((prev) => {
      const removedIndices = new Set<number>();
      const removedIds = new Set<string>();
      prev.opf.manifest.forEach((item, idx) => {
        if (resolveOpfHref(prev.opfPath, item.href) === targetPath) {
          removedIndices.add(idx);
          removedIds.add(item.id);
        }
      });
      const nextEntries = new Map(prev.entries);
      nextEntries.delete(targetPath);

      let nextOpf = prev.opf;
      if (removedIndices.size > 0) {
        const survivingManifest = nextOpf.manifest.filter((_, idx) => !removedIndices.has(idx));
        nextOpf = { ...nextOpf, manifest: survivingManifest };
        for (const id of removedIds) {
          if (!survivingManifest.some((item) => item.id === id)) {
            nextOpf = clearCoverIfMatches(nextOpf, id);
          }
        }
      }
      return {
        ...prev,
        entries: nextEntries,
        opf: nextOpf,
      };
    });
    setPendingRemove(null);
    if (danglingDocs.length > 0) {
      pushLog(
        'warning',
        fillTemplate(tr.warn_dangling_ref, {
          path: danglingDocs[0],
          image: targetPath,
        }),
      );
    } else {
      pushLog('warning', fillTemplate(tr.log_image_removed, { path: targetPath }));
    }
  };

  const { frameClass, dividerClass, mutedClass, secondaryBtn, primaryBtn } = tokens;
  const activeLogKind: LogKind = log?.kind ?? 'info';
  const activeLogText = log?.text ?? tr.status_ready;
  const activeLogId = log?.id ?? 0;

  const logColor =
    activeLogKind === 'error'
      ? isDark
        ? 'text-red-400'
        : 'text-red-700'
      : activeLogKind === 'warning'
        ? isDark
          ? 'text-amber-300'
          : 'text-amber-800'
        : activeLogKind === 'success'
          ? isDark
            ? 'text-green-300'
            : 'text-green-800'
          : mutedClass;

  return (
    <div>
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
        accept="image/png,image/jpeg,image/webp,image/gif,image/svg+xml,image/avif,.svgz"
        className="hidden"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) void handleAddImage(f);
          e.target.value = '';
        }}
      />

      <section
        onDragEnter={(e) => {
          if (!shouldAcceptDrop(e.dataTransfer.types, saving, anyModalOpen)) return;
          e.preventDefault();
          dragDepthRef.current += 1;
          setIsDragging(true);
        }}
        onDragOver={(e) => {
          if (!shouldAcceptDrop(e.dataTransfer.types, saving, anyModalOpen)) return;
          e.preventDefault();
        }}
        onDragLeave={(e) => {
          if (dragDepthRef.current === 0) return;
          e.preventDefault();
          dragDepthRef.current = Math.max(0, dragDepthRef.current - 1);
          if (dragDepthRef.current === 0) setIsDragging(false);
        }}
        onDrop={handleDrop}
        className={`relative border-[1.5px] rounded-none font-eink transition-colors ${frameClass} ${
          isDragging ? 'outline-2 outline-offset-4 outline-current' : ''
        }`}
      >
        {/* Focused Document Action Bar (no duplicate brand logo or global links) */}
        <div
          className={`px-5 py-3 border-b flex flex-wrap items-center justify-between gap-4 ${dividerClass}`}
        >
          <div className="flex items-center gap-3 flex-1 min-w-0">
            <BookOpen className="w-5 h-5 shrink-0" aria-hidden="true" />
            {book ? (
              <div className="min-w-0 flex flex-wrap items-baseline gap-x-2 gap-y-0.5">
                <h1 className="text-base font-bold leading-tight truncate" title={book.fileName}>
                  {book.fileName}
                </h1>
                <span className={`text-xs font-mono tabular-nums ${mutedClass}`}>
                  EPUB {book.opf.version} · {formatBytes(book.originalSizeBytes)}
                </span>
                {book.dirty && (
                  <span className="text-xs font-bold text-amber-800 dark:text-amber-300">
                    · {tr.label_unsaved}
                  </span>
                )}
              </div>
            ) : (
              <h1 className="text-base font-bold leading-tight">{tr.heading_drop_epub}</h1>
            )}
          </div>

          <div className="flex items-center gap-2 flex-wrap">
            <button
              type="button"
              disabled={saving}
              onClick={() => requestBookAction({ kind: 'pick-open' })}
              className={`inline-flex items-center gap-2 px-3.5 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer whitespace-nowrap ${secondaryBtn}`}
            >
              <FolderOpen className="w-4 h-4 shrink-0" aria-hidden="true" />
              <span>{tr.btn_open_epub}</span>
            </button>

            <button
              type="button"
              disabled={saving || undoStack.length === 0 || !book}
              onClick={handleUndo}
              title={ui.undoShortcutTitle}
              className={`inline-flex items-center gap-1.5 px-3 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer whitespace-nowrap ${secondaryBtn}`}
            >
              <Undo2 className="w-4 h-4 shrink-0" aria-hidden="true" />
              <span>{tr.btn_undo}</span>
            </button>

            <button
              type="button"
              disabled={!book || saving}
              onClick={() => book && void requestSave(book.fileName)}
              className={`inline-flex items-center gap-2 px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer whitespace-nowrap ${primaryBtn}`}
            >
              {justSaved ? (
                <Check className="w-4 h-4 shrink-0 ui-pop" aria-hidden="true" />
              ) : (
                <Save className="w-4 h-4 shrink-0" aria-hidden="true" />
              )}
              <span>
                {saving
                  ? savePct > 0
                    ? `${ui.saving} ${savePct}%`
                    : ui.saving
                  : justSaved
                    ? ui.saved
                    : tr.btn_save}
              </span>
            </button>

            <button
              type="button"
              disabled={!book || saving}
              onClick={() => {
                if (!book) return;
                setSaveAsName(book.fileName);
                setShowSaveAs(true);
              }}
              className={`inline-flex items-center gap-1.5 px-3.5 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer whitespace-nowrap ${secondaryBtn}`}
            >
              <Upload className="w-4 h-4 rotate-180 shrink-0" aria-hidden="true" />
              <span>{tr.btn_save_as}</span>
            </button>

            <button
              type="button"
              onClick={() =>
                onPrefsChange({ ...prefs, theme: isDark ? 'light' : 'dark' })
              }
              title={isDark ? tr.theme_light_label : tr.theme_dark_label}
              aria-label={isDark ? tr.theme_light_label : tr.theme_dark_label}
              className={`inline-flex items-center justify-center w-[38px] h-[38px] border rounded-none cursor-pointer shrink-0 ${secondaryBtn}`}
            >
              {isDark ? <Sun className="w-4 h-4" aria-hidden="true" /> : <Moon className="w-4 h-4" aria-hidden="true" />}
            </button>
          </div>
        </div>

        {/* Single-Elevation Split Workspace */}
        {loadingSample ? (
          <div
            role="status"
            aria-busy="true"
            aria-label={ui.loadingEditor}
            className="grid grid-cols-1 lg:grid-cols-[380px_1fr] lg:divide-x divide-black/15 dark:divide-white/20 min-h-[540px]"
          >
            <div className="p-5 space-y-4">
              <div className="h-5 w-40 bg-black/10 dark:bg-white/10" />
              <div className="max-w-[260px] mx-auto aspect-[3/4] bg-black/5 dark:bg-white/5 border border-current/15" />
              <div className="h-12 bg-black/5 dark:bg-white/5" />
            </div>
            <div className="p-5 space-y-4">
              <div className="h-9 w-72 bg-black/10 dark:bg-white/10" />
              <div className="grid grid-cols-2 gap-4">
                <div className="h-10 bg-black/5 dark:bg-white/5" />
                <div className="h-10 bg-black/5 dark:bg-white/5" />
                <div className="h-10 bg-black/5 dark:bg-white/5" />
                <div className="h-10 bg-black/5 dark:bg-white/5" />
              </div>
            </div>
          </div>
        ) : !book ? (
          <div className="min-h-[500px] flex flex-col items-center justify-center text-center p-8">
            <BookOpen className="w-9 h-9 mb-4" aria-hidden="true" />
            <h2 className="text-lg font-bold text-balance">{tr.heading_drop_epub}</h2>
            <p className={`text-sm max-w-md mt-2 leading-relaxed ${mutedClass}`}>
              {ui.emptyHeroDesc}
            </p>
            <div className="flex flex-wrap items-center justify-center gap-3 mt-6">
              <button
                type="button"
                onClick={() => epubInputRef.current?.click()}
                className={`inline-flex items-center gap-2 px-5 py-2.5 min-h-[40px] text-sm font-bold border rounded-none cursor-pointer ${primaryBtn}`}
              >
                <FolderOpen className="w-4 h-4" />
                <span>{tr.btn_open_epub}…</span>
              </button>
              <button
                type="button"
                onClick={() => void executePendingAction({ kind: 'load-sample' })}
                className={`inline-flex items-center gap-2 px-4 py-2.5 min-h-[40px] text-sm border rounded-none cursor-pointer ${secondaryBtn}`}
              >
                <span>{ui.loadSample}</span>
              </button>
            </div>
          </div>
        ) : (
          <fieldset
            disabled={saving}
            aria-busy={saving}
            className="grid grid-cols-1 lg:grid-cols-[380px_1fr] lg:divide-x divide-black/15 dark:divide-white/20 items-stretch min-w-0 border-0 p-0 m-0"
          >
            <CoverPanel
              images={images}
              selectedImage={selectedImage}
              tokens={tokens}
              tr={tr}
              ui={ui}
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
              validationIssues={validationIssues}
              tokens={tokens}
              tr={tr}
              ui={ui}
              onTabChange={setActiveTab}
              onMutateBook={mutateBook}
              onCoalesceReset={handleCoalesceReset}
              onCloseBook={() => requestBookAction({ kind: 'close' })}
            />
          </fieldset>
        )}

        {/* Drag-and-drop subtle overlay */}
        {isDragging && (
          <div className="pointer-events-none absolute inset-0 bg-white/90 dark:bg-black/90 flex items-center justify-center p-6 ui-modal-backdrop">
            <div className="border-2 border-dashed border-current px-8 py-6 text-center">
              <p className="text-base font-bold">{tr.heading_drop_epub}</p>
              <p className={`text-xs mt-1 ${mutedClass}`}>{tr.drop_hint}</p>
            </div>
          </div>
        )}

        {/* Clean Action Log Footer (real operation state + shortcut hint) */}
        <div
          className={`px-5 py-2.5 border-t text-xs font-mono tabular-nums flex flex-wrap items-center justify-between gap-3 ${dividerClass}`}
        >
          <span
            key={activeLogId}
            role={activeLogKind === 'error' ? 'alert' : 'status'}
            aria-live={activeLogKind === 'error' ? 'assertive' : 'polite'}
            aria-atomic="true"
            className={`ui-log-in ${logColor}`}
          >
            {activeLogText}
          </span>
          <span className={`hidden sm:inline ${mutedClass}`}>
            {ui.shortcutsHint}
          </span>
        </div>
      </section>

      <SaveAsModal
        open={showSaveAs}
        book={book}
        fileName={saveAsName}
        tokens={tokens}
        tr={tr}
        ui={ui}
        onFileNameChange={setSaveAsName}
        onCancel={() => setShowSaveAs(false)}
        onConfirm={(target) => {
          setShowSaveAs(false);
          void requestSave(target);
        }}
      />

      <ValidationSaveModal
        open={pendingValidationSave !== null}
        issues={validationIssues}
        tokens={tokens}
        tr={tr}
        onCancel={() => {
          setPendingValidationSave(null);
          setPendingAction(null);
        }}
        onSaveAnyway={() => {
          const target = pendingValidationSave;
          const queuedAction = pendingAction;
          setPendingValidationSave(null);
          if (!target) return;
          void executeSaveForced(target).then((ok) => {
            if (ok && queuedAction) {
              setPendingAction(null);
              void executePendingAction(queuedAction);
            } else if (!ok && queuedAction) {
              setPendingAction(null);
            }
          });
        }}
      />

      <RemoveImageModal
        asset={pendingRemove}
        tokens={tokens}
        tr={tr}
        onCancel={() => setPendingRemove(null)}
        onConfirm={confirmRemoveImage}
      />

      <SavingProgressModal
        open={saving}
        percent={savePct}
        cancelling={saveCancelling}
        tokens={tokens}
        tr={tr}
        ui={ui}
        onCancel={() => {
          saveCancelRef.current = true;
          setSaveCancelling(true);
        }}
      />

      <UnsavedChangesModal
        open={pendingAction !== null && pendingValidationSave === null && !saving}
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
          void requestSave(book.fileName).then((ok) => {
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
