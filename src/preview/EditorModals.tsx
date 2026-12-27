import { useEffect, useRef, useState } from 'react';
import { AlertTriangle, X } from 'lucide-react';
import { normalizeSaveAsFilename } from './editorHelpers';
import {
  type EpubBook,
  type ImageAsset,
  type ValidationMessage,
} from './epubEngine';
import {
  type PreviewUiText,
  type Translations,
  fillTemplate,
  getPreviewUiText,
} from './i18n';
import { useModalFocusTrap } from './modalA11y';
import { type EInkTokens } from './themeTokens';

interface SaveAsModalProps {
  open: boolean;
  book: EpubBook | null;
  fileName: string;
  tokens: EInkTokens;
  tr: Translations;
  ui?: PreviewUiText;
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
  ui = getPreviewUiText('en'),
  onFileNameChange,
  onCancel,
  onConfirm,
}: SaveAsModalProps) {
  const dialogRef = useRef<HTMLFormElement | null>(null);
  const [nameError, setNameError] = useState(false);
  useEffect(() => {
    if (open) setNameError(false);
  }, [open]);
  useModalFocusTrap(open && Boolean(book), dialogRef, onCancel);
  if (!open || !book) return null;
  const { frameClass, dividerClass, inputClass, secondaryBtn, primaryBtn } = tokens;

  return (
    <div
      className="fixed inset-0 z-50 bg-black/55 flex items-center justify-center p-4 ui-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="nufolio-save-as-title"
      onClick={onCancel}
    >
      <form
        ref={dialogRef}
        tabIndex={-1}
        className={`border-[1.5px] max-w-md w-full p-5 font-eink ui-modal-card ${frameClass}`}
        onClick={(e) => e.stopPropagation()}
        onSubmit={(e) => {
          e.preventDefault();
          const normalized = normalizeSaveAsFilename(fileName);
          if (!normalized) {
            setNameError(true);
            return;
          }
          setNameError(false);
          onConfirm(normalized);
        }}
      >
        <div className={`flex items-center justify-between pb-3 border-b ${dividerClass}`}>
          <h2 id="nufolio-save-as-title" className="text-base font-bold">
            {tr.btn_save_as}…
          </h2>
          <button
            type="button"
            onClick={onCancel}
            aria-label={tr.btn_close}
            className={`inline-flex items-center justify-center w-8 h-8 border rounded-none cursor-pointer ${secondaryBtn}`}
          >
            <X className="w-4 h-4" />
          </button>
        </div>
        <label className="block space-y-1.5 py-5">
          <span className="text-sm font-bold block">{ui.targetFilename}</span>
          <input
            type="text"
            data-autofocus
            aria-invalid={nameError}
            aria-describedby={nameError ? 'nufolio-save-as-error' : undefined}
            value={fileName}
            onChange={(e) => {
              onFileNameChange(e.target.value);
              if (nameError) setNameError(false);
            }}
            className={`w-full px-3 py-2 min-h-[40px] text-sm font-mono border rounded-none ${inputClass}`}
          />
          {nameError && (
            <span
              id="nufolio-save-as-error"
              role="alert"
              className="block text-xs font-bold text-red-700 dark:text-red-400"
            >
              {ui.saveAsEmptyError}
            </span>
          )}
        </label>
        <div className="flex items-center justify-end gap-3">
          <button
            type="button"
            onClick={onCancel}
            className={`px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer ${secondaryBtn}`}
          >
            {tr.btn_cancel}
          </button>
          <button
            type="submit"
            className={`px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer ${primaryBtn}`}
          >
            {tr.btn_save}
          </button>
        </div>
      </form>
    </div>
  );
}

interface SavingProgressModalProps {
  open: boolean;
  percent: number;
  cancelling?: boolean;
  tokens: EInkTokens;
  tr: Translations;
  ui?: PreviewUiText;
  onCancel: () => void;
}

export function SavingProgressModal({
  open,
  percent,
  cancelling = false,
  tokens,
  tr,
  ui = getPreviewUiText('en'),
  onCancel,
}: SavingProgressModalProps) {
  const dialogRef = useRef<HTMLDivElement | null>(null);
  useModalFocusTrap(open, dialogRef, onCancel);
  if (!open) return null;
  const clamped = Math.min(100, Math.max(0, Math.round(percent)));
  const { frameClass, dividerClass, secondaryBtn, isDark } = tokens;

  return (
    <div
      className="fixed inset-0 z-50 bg-black/55 flex items-center justify-center p-4 ui-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="nufolio-saving-title"
    >
      <div
        ref={dialogRef}
        tabIndex={-1}
        className={`border-[1.5px] max-w-sm w-full p-5 font-eink ui-modal-card ${frameClass}`}
      >
        <h2 id="nufolio-saving-title" className={`text-base font-bold pb-3 border-b ${dividerClass}`}>
          {cancelling ? ui.cancelling : ui.saving}
        </h2>
        <div className="py-5 space-y-3">
          <div className="flex items-center justify-between text-xs font-mono tabular-nums">
            <span>{tr.btn_save}</span>
            <span>{clamped}%</span>
          </div>
          <div
            role="progressbar"
            aria-labelledby="nufolio-saving-title"
            aria-valuenow={clamped}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuetext={`${clamped}%`}
            className={`w-full h-3 border ${isDark ? 'border-white' : 'border-black'}`}
          >
            <div
              className={`h-full transition-[width] duration-150 ${isDark ? 'bg-white' : 'bg-black'}`}
              style={{ width: `${clamped}%` }}
            />
          </div>
        </div>
        <div className="flex items-center justify-end">
          <button
            type="button"
            disabled={cancelling}
            onClick={onCancel}
            className={`px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer disabled:opacity-60 disabled:cursor-not-allowed ${secondaryBtn}`}
          >
            {cancelling ? ui.cancelling : tr.btn_cancel}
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
  const dialogRef = useRef<HTMLDivElement | null>(null);
  useModalFocusTrap(Boolean(asset), dialogRef, onCancel);
  if (!asset) return null;
  const { frameClass, dividerClass, secondaryBtn, primaryBtn } = tokens;

  return (
    <div
      className="fixed inset-0 z-50 bg-black/55 flex items-center justify-center p-4 ui-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="nufolio-remove-img-title"
      onClick={onCancel}
    >
      <div
        ref={dialogRef}
        tabIndex={-1}
        className={`border-[1.5px] max-w-md w-full p-5 font-eink ui-modal-card ${frameClass}`}
        onClick={(e) => e.stopPropagation()}
      >
        <h2 id="nufolio-remove-img-title" className={`text-base font-bold pb-3 border-b ${dividerClass}`}>
          {tr.remove_image_title}
        </h2>
        <p className="text-sm mt-4 leading-relaxed break-all">
          {fillTemplate(tr.remove_image_prompt, { path: asset.archivePath })}
        </p>
        {asset.isCover && (
          <p className="text-xs mt-3 font-bold text-amber-800 dark:text-amber-300">
            {tr.warn_cover_remove}
          </p>
        )}
        {asset.xhtmlRefs > 0 && (
          <p className="text-xs mt-2 font-bold text-red-700 dark:text-red-400">
            {fillTemplate(tr.warn_xhtml_refs, { count: asset.xhtmlRefs })}
          </p>
        )}
        <div className="flex items-center justify-end gap-3 mt-6">
          <button
            type="button"
            onClick={onCancel}
            className={`px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer ${secondaryBtn}`}
          >
            {tr.btn_cancel}
          </button>
          <button
            type="button"
            onClick={onConfirm}
            className={`px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer ${primaryBtn}`}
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
  const dialogRef = useRef<HTMLDivElement | null>(null);
  useModalFocusTrap(open, dialogRef, onCancel);
  if (!open) return null;
  const { frameClass, dividerClass, secondaryBtn, primaryBtn } = tokens;

  return (
    <div
      className="fixed inset-0 z-50 bg-black/55 flex items-center justify-center p-4 ui-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="nufolio-unsaved-title"
      onClick={onCancel}
    >
      <div
        ref={dialogRef}
        tabIndex={-1}
        className={`border-[1.5px] max-w-md w-full p-5 font-eink ui-modal-card ${frameClass}`}
        onClick={(e) => e.stopPropagation()}
      >
        <h2 id="nufolio-unsaved-title" className={`text-base font-bold pb-3 border-b ${dividerClass}`}>
          {tr.unsaved_title}
        </h2>
        <p className="text-sm mt-4 leading-relaxed">{tr.unsaved_prompt}</p>
        <div className="flex flex-wrap items-center justify-end gap-2.5 mt-6">
          <button
            type="button"
            onClick={onCancel}
            className={`px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer ${secondaryBtn}`}
          >
            {tr.btn_cancel}
          </button>
          <button
            type="button"
            onClick={onDiscard}
            className={`px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer ${secondaryBtn}`}
          >
            {tr.btn_discard}
          </button>
          <button
            type="button"
            onClick={onSaveAndContinue}
            className={`px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer ${primaryBtn}`}
          >
            {tr.btn_save}
          </button>
        </div>
      </div>
    </div>
  );
}

interface ValidationSaveModalProps {
  open: boolean;
  issues: ValidationMessage[];
  tokens: EInkTokens;
  tr: Translations;
  onCancel: () => void;
  onSaveAnyway: () => void;
}

export function ValidationSaveModal({
  open,
  issues,
  tokens,
  tr,
  onCancel,
  onSaveAnyway,
}: ValidationSaveModalProps) {
  const dialogRef = useRef<HTMLDivElement | null>(null);
  useModalFocusTrap(open, dialogRef, onCancel);
  if (!open) return null;
  const { frameClass, dividerClass, secondaryBtn, primaryBtn } = tokens;

  return (
    <div
      className="fixed inset-0 z-50 bg-black/55 flex items-center justify-center p-4 ui-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="nufolio-validation-save-title"
      onClick={onCancel}
    >
      <div
        ref={dialogRef}
        tabIndex={-1}
        className={`border-[1.5px] max-w-md w-full p-5 font-eink ui-modal-card ${frameClass}`}
        onClick={(e) => e.stopPropagation()}
      >
        <div className={`flex items-center gap-2 pb-3 border-b ${dividerClass}`}>
          <AlertTriangle className="w-4 h-4 text-red-700 dark:text-red-400 shrink-0" aria-hidden="true" />
          <h2 id="nufolio-validation-save-title" className="text-base font-bold">
            {tr.heading_validation}
          </h2>
        </div>
        <p className="text-sm mt-4 leading-relaxed">{tr.validation_save_anyway}</p>
        <ul className="mt-3 pl-5 list-disc space-y-1 text-xs text-red-700 dark:text-red-400">
          {issues.map((issue, idx) => (
            <li key={`${issue.field}-${idx}`}>{issue.message}</li>
          ))}
        </ul>
        <div className="flex items-center justify-end gap-3 mt-6">
          <button
            type="button"
            onClick={onCancel}
            className={`px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer ${secondaryBtn}`}
          >
            {tr.btn_cancel}
          </button>
          <button
            type="button"
            onClick={onSaveAnyway}
            className={`px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer ${primaryBtn}`}
          >
            {tr.btn_save_anyway}
          </button>
        </div>
      </div>
    </div>
  );
}
