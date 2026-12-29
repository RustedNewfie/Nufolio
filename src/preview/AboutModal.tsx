import { useRef } from 'react';
import { ExternalLink, Mail, X } from 'lucide-react';
import { type LangCode, getPreviewUiText, getTranslations } from './i18n';
import { useModalFocusTrap } from './modalA11y';
import { getEInkTokens } from './themeTokens';

interface AboutModalProps {
  open: boolean;
  onClose: () => void;
  isDark?: boolean;
  lang?: LangCode;
}

export function AboutModal({
  open,
  onClose,
  isDark = false,
  lang = 'en',
}: AboutModalProps) {
  const dialogRef = useRef<HTMLDivElement | null>(null);
  useModalFocusTrap(open, dialogRef, onClose);

  if (!open) return null;

  const tr = getTranslations(lang);
  const ui = getPreviewUiText(lang);
  const { frameClass, dividerClass, mutedClass, secondaryBtn, primaryBtn } =
    getEInkTokens(isDark);

  const renderMadeWith = (label: string) => {
    const heart = label.includes('❤️') ? '❤️' : label.includes('❤') ? '❤' : label.includes('♥') ? '♥' : null;
    if (!heart) return label;
    const [before, ...rest] = label.split(heart);
    return (
      <>
        {before}
        <span className="text-red-600 dark:text-red-400" aria-label={ui.loveAria}>&#x2764;&#xFE0E;</span>
        {rest.join(heart)}
      </>
    );
  };

  return (
    <div
      className="fixed inset-0 z-50 bg-black/55 flex items-center justify-center p-4 ui-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="nufolio-about-title"
      onClick={onClose}
    >
      <div
        ref={dialogRef}
        tabIndex={-1}
        className={`border-[1.5px] max-w-[520px] w-full rounded-none font-eink ui-modal-card ${frameClass}`}
        onClick={(e) => e.stopPropagation()}
      >
        <div className={`px-5 py-3.5 border-b flex items-center justify-between ${dividerClass}`}>
          <h2 id="nufolio-about-title" className="text-base font-bold tracking-tight">
            {tr.about_title}
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label={tr.btn_close}
            className={`inline-flex items-center justify-center w-8 h-8 border rounded-none cursor-pointer ${secondaryBtn}`}
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 space-y-5">
          <div className="flex items-start gap-4">
            <img
              src="/icon.png"
              alt="Nufolio Newfoundland dog aligning a hardcover book cover"
              referrerPolicy="no-referrer"
              className="w-16 h-16 border border-current object-contain bg-white shrink-0"
            />
            <div>
              <h3 className="text-base font-bold leading-snug">Nufolio</h3>
              <p className={`text-xs font-mono tabular-nums mt-0.5 ${mutedClass}`}>
                {tr.label_version} {__APP_VERSION__} (MIT License)
              </p>
              <p className={`text-xs mt-2 leading-relaxed ${mutedClass}`}>{tr.about_desc}</p>
            </div>
          </div>

          <div className={`pt-4 border-t space-y-2.5 text-xs ${dividerClass}`}>
            <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1">
              <span className="font-bold">{tr.label_website}</span>
              <a
                href="https://RustedNewfie.github.io"
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 hover:underline break-all ui-focus"
              >
                <span>RustedNewfie.github.io</span>
                <span className="sr-only">{ui.opensInNewTab}</span>
                <ExternalLink className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
              </a>
            </div>
            <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1">
              <span className="font-bold">{tr.label_email}</span>
              <a
                href="mailto:RustedNewfie@iCloud.com"
                className="inline-flex items-center gap-1 hover:underline break-all ui-focus"
              >
                <span>RustedNewfie@iCloud.com</span>
                <Mail className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
              </a>
            </div>
            <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1">
              <span className="font-bold">{tr.label_icons_credit}</span>
              <a
                href="https://lucide.dev"
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 hover:underline break-all ui-focus"
              >
                <span>Lucide Icons (ISC)</span>
                <span className="sr-only">{ui.opensInNewTab}</span>
                <ExternalLink className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
              </a>
            </div>
            <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1">
              <span className="font-bold">{tr.about_spec_reference}</span>
              <a
                href="https://github.com/Sigil-Ebook/Sigil"
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 hover:underline break-all ui-focus"
              >
                <span>Sigil-Ebook/Sigil</span>
                <span className="sr-only">{ui.opensInNewTab}</span>
                <ExternalLink className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
              </a>
            </div>
            <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1">
              <span className="font-bold">{tr.label_companion_apps}</span>
              <span className="inline-flex items-center gap-2">
                <a
                  href="https://github.com/RustedNewfie/Nuflow"
                  target="_blank"
                  rel="noreferrer"
                  className="hover:underline ui-focus"
                >
                  Nuflow
                  <span className="sr-only">{ui.opensInNewTab}</span>
                </a>
                <span aria-hidden="true">·</span>
                <a
                  href="https://github.com/RustedNewfie/Nuframe"
                  target="_blank"
                  rel="noreferrer"
                  className="hover:underline ui-focus"
                >
                  Nuframe
                  <span className="sr-only">{ui.opensInNewTab}</span>
                </a>
              </span>
            </div>
          </div>

          <div className={`border p-4 space-y-3 ${dividerClass}`}>
            <p className="text-xs leading-relaxed">{tr.about_star_text}</p>
            <a
              href="https://github.com/RustedNewfie/Nufolio"
              target="_blank"
              rel="noreferrer"
              className={`inline-flex items-center gap-2 px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer whitespace-nowrap ui-focus ${primaryBtn}`}
            >
              <span aria-hidden="true">&#x2605;</span>
              <span>{tr.btn_star_github}</span>
              <span className="sr-only">{ui.opensInNewTab}</span>
            </a>
          </div>

          <div className={`pt-4 border-t flex items-center justify-between gap-4 ${dividerClass}`}>
            <p className={`text-xs ${mutedClass}`}>{renderMadeWith(tr.label_made_with)}</p>
            <button
              type="button"
              onClick={onClose}
              className={`px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer whitespace-nowrap shrink-0 ${primaryBtn}`}
            >
              {tr.btn_close}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
