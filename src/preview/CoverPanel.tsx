import { BookOpen, Check, ImagePlus, Trash2 } from 'lucide-react';
import { type ImageAsset, formatBytes } from './epubEngine';
import { type Translations } from './i18n';
import { type EInkTokens } from './themeTokens';

interface CoverPanelProps {
  images: ImageAsset[];
  selectedImage: ImageAsset | null;
  tokens: EInkTokens;
  tr: Translations;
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
  onSelectImage,
  onAddImageClick,
  onSetCover,
  onRequestRemove,
}: CoverPanelProps) {
  const { isDark, panelBorder, mutedClass, secondaryBtn } = tokens;

  return (
    <div className={`border p-4 flex flex-col min-w-0 ${panelBorder}`}>
      <div className="flex items-center justify-between gap-2 pb-2.5 border-b border-current/20">
        <h2 className="text-sm font-bold">{tr.heading_cover_images}</h2>
        <button
          type="button"
          onClick={onAddImageClick}
          className={`inline-flex items-center gap-1.5 px-2.5 py-1 text-xs border rounded-none cursor-pointer transition-colors whitespace-nowrap ${secondaryBtn}`}
        >
          <ImagePlus className="w-3.5 h-3.5" />
          <span>{tr.btn_add_image}</span>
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
            <span>No image files inside this EPUB. Click {tr.btn_add_image} to import one.</span>
          </div>
        )}
      </div>

      {/* All Embedded Images List */}
      <div className="mt-auto pt-3 border-t border-current/20">
        <div className="flex items-center justify-between text-xs mb-2">
          <span className="font-bold">All Images in EPUB</span>
          <span className={`font-mono tabular-nums ${mutedClass}`}>{images.length} total</span>
        </div>
        <div className="space-y-1.5 max-h-[210px] overflow-y-auto pr-0.5">
          {images.map((asset) => {
            const active = selectedImage?.archivePath === asset.archivePath;
            return (
              <div
                key={asset.archivePath}
                onClick={() => onSelectImage(asset.archivePath)}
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
                      onClick={() => onSetCover(asset)}
                      title={tr.btn_set_cover}
                      className={`px-2 py-1 text-[10px] font-bold border rounded-none cursor-pointer transition-colors whitespace-nowrap ${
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
                    <Check className="w-3.5 h-3.5 mr-1" aria-label="Active cover" />
                  )}
                  <button
                    type="button"
                    onClick={() => onRequestRemove(asset)}
                    title={tr.btn_remove}
                    aria-label={`${tr.btn_remove} ${asset.href}`}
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
  );
}
