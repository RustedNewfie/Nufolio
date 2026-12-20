import { X } from 'lucide-react';
import { type EpubBook, type ImageAsset } from './epubEngine';
import { type Translations } from './i18n';
import { type EInkTokens } from './themeTokens';

interface SaveAsModalProps {
  open: boolean;
  book: EpubBook | null;
  fileName: string;
  tokens: EInkTokens;
  tr: Translations;
  onFileNameChange: (name: string) => void;
  onCancel: () => void;
  onConfirm: (targetName: string) => void;
}

export function SaveAsModal({
  open,
  book,
  fileName,
  tokens,
  tr,
  onFileNameChange,
  onCancel,
  onConfirm,
}: SaveAsModalProps) {
  if (!open || !book) return null;
  const { frameClass, inputClass, secondaryBtn, primaryBtn } = tokens;

  return (
    <div
      className="fixed inset-0 z-50 bg-black/50 flex items-center justify-center p-4"
      onClick={onCancel}
    >
      <div
        className={`border-[1.5px] max-w-md w-full p-5 font-eink ${frameClass}`}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between pb-3 border-b border-current/20">
          <h2 className="text-sm font-bold">{tr.btn_save_as}…</h2>
          <button
            type="button"
            onClick={onCancel}
            aria-label={tr.btn_close}
            className={`p-1 border rounded-none cursor-pointer ${secondaryBtn}`}
          >
            <X className="w-4 h-4" />
          </button>
        </div>
        <label className="block space-y-1.5 py-4">
          <span className="text-xs font-bold">Target EPUB Filename</span>
          <input
            type="text"
            value={fileName}
            onChange={(e) => onFileNameChange(e.target.value)}
            className={`w-full px-3 py-2 text-xs font-mono border rounded-none ${inputClass}`}
          />
        </label>
        <div className="flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={onCancel}
            className={`px-4 py-1.5 text-xs border rounded-none cursor-pointer ${secondaryBtn}`}
          >
            {tr.btn_cancel}
          </button>
          <button
            type="button"
            onClick={() => onConfirm(fileName.trim() || book.fileName)}
            className={`px-4 py-1.5 text-xs font-bold border rounded-none cursor-pointer ${primaryBtn}`}
          >
            {tr.btn_save}
          </button>
        </div>
      </div>
    </div>
  );
}

interface RemoveImageModalProps {
  asset: ImageAsset | null;
  tokens: EInkTokens;
  tr: Translations;
  onCancel: () => void;
  onConfirm: () => void;
}

export function RemoveImageModal({
  asset,
  tokens,
  tr,
  onCancel,
  onConfirm,
}: RemoveImageModalProps) {
  if (!asset) return null;
  const { frameClass, secondaryBtn, primaryBtn } = tokens;

  return (
    <div
      className="fixed inset-0 z-50 bg-black/50 flex items-center justify-center p-4"
      onClick={onCancel}
    >
      <div
        className={`border-[1.5px] max-w-md w-full p-5 font-eink ${frameClass}`}
        onClick={(e) => e.stopPropagation()}
      >
        <h2 className="text-sm font-bold pb-2.5 border-b border-current/20">
          {tr.remove_image_title}
        </h2>
        <p className="text-xs mt-3 leading-relaxed">
          Remove <span className="font-mono font-bold">{asset.archivePath}</span> from this
          EPUB archive?
        </p>
        {asset.isCover && (
          <p className="text-xs mt-2 font-bold">
            This is the active cover image. Cover pointers will be cleared cleanly.
          </p>
        )}
        {asset.xhtmlRefs > 0 && (
          <p className="text-xs mt-2 text-red-700 dark:text-red-400">
            Warning: {asset.xhtmlRefs} XHTML file(s) currently reference this image.
          </p>
        )}
        <div className="flex items-center justify-end gap-2 mt-5">
          <button
            type="button"
            onClick={onCancel}
            className={`px-4 py-1.5 text-xs border rounded-none cursor-pointer ${secondaryBtn}`}
          >
            {tr.btn_cancel}
          </button>
          <button
            type="button"
            onClick={onConfirm}
            className={`px-4 py-1.5 text-xs font-bold border rounded-none cursor-pointer ${primaryBtn}`}
          >
            {tr.btn_remove}
          </button>
        </div>
      </div>
    </div>
  );
}

interface UnsavedChangesModalProps {
  open: boolean;
  tokens: EInkTokens;
  tr: Translations;
  onSaveAndContinue: () => void;
  onDiscard: () => void;
  onCancel: () => void;
}

export function UnsavedChangesModal({
  open,
  tokens,
  tr,
  onSaveAndContinue,
  onDiscard,
  onCancel,
}: UnsavedChangesModalProps) {
  if (!open) return null;
  const { frameClass, secondaryBtn, primaryBtn } = tokens;

  return (
    <div
      className="fixed inset-0 z-50 bg-black/50 flex items-center justify-center p-4"
      role="dialog"
      aria-modal="true"
      onClick={onCancel}
    >
      <div
        className={`border-[1.5px] max-w-md w-full p-5 font-eink ${frameClass}`}
        onClick={(e) => e.stopPropagation()}
      >
        <h2 className="text-sm font-bold pb-2.5 border-b border-current/20">
          {tr.unsaved_title}
        </h2>
        <p className="text-xs mt-3 leading-relaxed">{tr.unsaved_prompt}</p>
        <div className="flex flex-wrap items-center justify-end gap-2 mt-5">
          <button
            type="button"
            onClick={onCancel}
            className={`px-3.5 py-1.5 text-xs border rounded-none cursor-pointer ${secondaryBtn}`}
          >
            {tr.btn_cancel}
          </button>
          <button
            type="button"
            onClick={onDiscard}
            className={`px-3.5 py-1.5 text-xs border rounded-none cursor-pointer ${secondaryBtn}`}
          >
            {tr.btn_discard}
          </button>
          <button
            type="button"
            onClick={onSaveAndContinue}
            className={`px-3.5 py-1.5 text-xs font-bold border rounded-none cursor-pointer ${primaryBtn}`}
          >
            {tr.btn_save}
          </button>
        </div>
      </div>
    </div>
  );
}
