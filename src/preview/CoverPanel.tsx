import { BookOpen, Check, FileImage, ImagePlus, Trash2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { formatRefCount } from './editorHelpers';
import { type ImageAsset, formatBytes } from './epubEngine';
import {
  type PreviewUiText,
  type Translations,
  fillTemplate,
  getPreviewUiText,
} from './i18n';
import { type EInkTokens } from './themeTokens';

interface CoverPanelProps {
  images: ImageAsset[];
  selectedImage: ImageAsset | null;
  tokens: EInkTokens;
  tr: Translations;
  ui?: PreviewUiText;
  onSelectImage: (archivePath: string) => void;
  onAddImageClick: () => void;
  onSetCover: (asset: ImageAsset) => void;
  onRequestRemove: (asset: ImageAsset) => void;
}

export function CoverPanel({
  images,
  selectedImage,
  tokens,
  tr,
  ui = getPreviewUiText('en'),
  onSelectImage,
  onAddImageClick,
  onSetCover,
  onRequestRemove,
}: CoverPanelProps) {
  const { isDark, dividerClass, subtleSurface, mutedClass, secondaryBtn } = tokens;
  const [brokenUrls, setBrokenUrls] = useState<Record<string, boolean>>({});

  useEffect(() => {
    const liveUrls = new Set(images.map((i) => i.objectUrl));
    setBrokenUrls((prev) => {
      let removed = false;
      const next: Record<string, boolean> = {};
      for (const [url, flag] of Object.entries(prev)) {
        if (liveUrls.has(url)) {
          next[url] = flag;
        } else {
          removed = true;
        }
      }
      return removed ? next : prev;
    });
  }, [images]);

  const markBroken = (url: string) => {
    setBrokenUrls((prev) => (prev[url] ? prev : { ...prev, [url]: true }));
  };

  return (
    <div className="p-5 flex flex-col min-w-0">
      <div className={`flex flex-wrap items-center justify-between gap-3 pb-3 border-b ${dividerClass}`}>
        <h2 className="text-base font-bold leading-snug min-w-0">{tr.heading_cover_images}</h2>
        <button
          type="button"
          onClick={onAddImageClick}
          className={`inline-flex items-center gap-1.5 px-3 py-1.5 min-h-[36px] text-xs font-bold border rounded-none cursor-pointer whitespace-nowrap shrink-0 ${secondaryBtn}`}
        >
          <ImagePlus className="w-4 h-4 shrink-0" aria-hidden="true" />
          <span>{tr.btn_add_image}</span>
        </button>
      </div>

      {/* Primary Cover Preview */}
      <div className="py-5 flex flex-col items-center">
        {selectedImage ? (
          <>
            <div
              className={`w-full max-w-[260px] aspect-[3/4] border flex items-center justify-center overflow-hidden ${
                isDark ? 'border-white/70' : 'border-black/80'
              } ${subtleSurface}`}
            >
              {brokenUrls[selectedImage.objectUrl] ? (
                <div className={`flex flex-col items-center justify-center p-4 text-center ${mutedClass}`}>
                  <FileImage className="w-8 h-8 mb-2" aria-hidden="true" />
                  <span className="text-xs font-mono font-bold">{ui.previewUnavailable}</span>
                  <span className="text-xs font-mono mt-1 break-all">{selectedImage.mediaType}</span>
                </div>
              ) : (
                <img
                  key={selectedImage.objectUrl}
                  src={selectedImage.objectUrl}
                  alt={selectedImage.href}
                  referrerPolicy="no-referrer"
                  onError={() => markBroken(selectedImage.objectUrl)}
                  className="w-full h-full object-contain ui-panel-in"
                />
              )}
            </div>
            <div
              className={`mt-3 text-center font-mono text-xs tabular-nums space-y-1 ${mutedClass}`}
            >
              <p className={`font-bold ${isDark ? 'text-white' : 'text-black'}`}>
                {selectedImage.isCover
                  ? ui.activeCover
                  : selectedImage.isOrphan
                    ? ui.orphanImage
                    : ui.embeddedImage}
                {' · '}
                {selectedImage.width && selectedImage.height
                  ? `${selectedImage.width}×${selectedImage.height} px`
                  : ui.vector}
              </p>
              <p className="break-all">
                {selectedImage.archivePath} · {formatBytes(selectedImage.sizeBytes)}
              </p>
            </div>
          </>
        ) : (
          <div
            className={`w-full max-w-[260px] aspect-[3/4] border border-dashed flex flex-col items-center justify-center p-5 text-center text-xs ${mutedClass} ${
              isDark ? 'border-white/40' : 'border-black/35'
            }`}
          >
            <BookOpen className="w-7 h-7 mb-2.5" aria-hidden="true" />
            <span>{tr.label_no_image}</span>
          </div>
        )}
      </div>

      {/* Embedded & Orphan Image Inventory */}
      <div className={`mt-auto pt-4 border-t ${dividerClass}`}>
        <div className="flex items-center justify-between text-xs mb-3">
          <span className="font-bold uppercase tracking-wider">{ui.archiveImages}</span>
          <span className={`font-mono tabular-nums ${mutedClass}`}>
            {fillTemplate(ui.totalCount, { count: images.length })}
          </span>
        </div>

        <div className="space-y-2 max-h-[240px] overflow-y-auto pr-0.5">
          {images.map((asset) => {
            const active = selectedImage?.archivePath === asset.archivePath;
            return (
              <div
                key={asset.archivePath}
                className={`border flex items-center gap-2 transition-colors ${
                  active
                    ? isDark
                      ? 'bg-white text-black border-white'
                      : 'bg-black text-white border-black'
                    : isDark
                      ? 'border-white/25 hover:border-white'
                      : 'border-black/20 hover:border-black'
                }`}
              >
                <button
                  type="button"
                  aria-pressed={active}
                  onClick={() => onSelectImage(asset.archivePath)}
                  className="flex-1 min-w-0 p-2.5 flex items-center gap-3 text-left cursor-pointer ui-focus"
                >
                  {brokenUrls[asset.objectUrl] ? (
                    <div
                      className={`w-9 h-11 border flex items-center justify-center shrink-0 bg-white text-black ${
                        active && !isDark ? 'border-neutral-400' : 'border-black/60'
                      }`}
                    >
                      <FileImage className="w-4 h-4" aria-hidden="true" />
                    </div>
                  ) : (
                    <img
                      src={asset.objectUrl}
                      alt=""
                      loading="lazy"
                      decoding="async"
                      referrerPolicy="no-referrer"
                      onError={() => markBroken(asset.objectUrl)}
                      className="w-9 h-11 object-cover border border-current shrink-0 bg-white"
                    />
                  )}
                  <div className="min-w-0 flex-1">
                    <p
                      className="font-mono text-xs font-bold truncate"
                      title={asset.archivePath}
                    >
                      {asset.href.split('/').pop()}
                    </p>
                    <p
                      className={`text-xs font-mono tabular-nums truncate mt-0.5 ${
                        active
                          ? isDark
                            ? 'text-neutral-700'
                            : 'text-neutral-300'
                          : mutedClass
                      }`}
                    >
                      {asset.isCover ? tr.label_cover_badge : asset.isOrphan ? tr.label_orphan_badge : ''}
                      {formatBytes(asset.sizeBytes)}
                      {asset.xhtmlRefs > 0
                        ? ` · ${formatRefCount(asset.xhtmlRefs, ui.refSingular, ui.refPlural)}`
                        : ''}
                    </p>
                  </div>
                </button>

                <div className="flex items-center gap-1.5 pr-2.5 shrink-0">
                  {!asset.isCover && (
                    <button
                      type="button"
                      onClick={() => onSetCover(asset)}
                      title={fillTemplate(ui.setCoverFor, {
                        name: asset.href.split('/').pop() ?? asset.href,
                      })}
                      aria-label={fillTemplate(ui.setCoverFor, {
                        name: asset.href.split('/').pop() ?? asset.href,
                      })}
                      className={`px-2.5 py-1.5 min-h-[32px] text-xs font-bold border rounded-none cursor-pointer whitespace-nowrap ui-press ui-focus ${
                        active
                          ? isDark
                            ? 'border-black text-black hover:bg-neutral-200'
                            : 'border-white text-white hover:bg-neutral-800'
                          : secondaryBtn
                      }`}
                    >
                      {tr.btn_set_cover}
                    </button>
                  )}
                  {asset.isCover && (
                    <span
                      role="img"
                      className="inline-flex items-center justify-center w-8 h-8 ui-pop"
                      title={ui.activeCover}
                      aria-label={ui.activeCover}
                    >
                      <Check className="w-4 h-4" aria-hidden="true" />
                    </span>
                  )}
                  <button
                    type="button"
                    onClick={() => onRequestRemove(asset)}
                    title={tr.btn_remove}
                    aria-label={`${tr.btn_remove} ${asset.href}`}
                    className={`inline-flex items-center justify-center w-8 h-8 border rounded-none cursor-pointer ui-press ui-focus ${
                      active
                        ? isDark
                          ? 'border-black text-black hover:bg-neutral-200'
                          : 'border-white text-white hover:bg-neutral-800'
                        : secondaryBtn
                    }`}
                  >
                    <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
