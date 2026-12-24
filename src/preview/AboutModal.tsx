import { ExternalLink, Mail, X } from 'lucide-react';
import { type LangCode, getTranslations } from './i18n';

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
  if (!open) return null;

  const tr = getTranslations(lang);
  const surface = isDark
    ? 'bg-black text-white border-white'
    : 'bg-white text-black border-black';
  const divider = isDark ? 'border-white/25' : 'border-black/20';
  const muted = isDark ? 'text-neutral-300' : 'text-neutral-700';
  const iconBtn = isDark
    ? 'border-white text-white hover:bg-neutral-800'
    : 'border-black text-black hover:bg-neutral-200';
  const primaryBtn = isDark
    ? 'bg-white text-black border-white hover:bg-neutral-200'
    : 'bg-black text-white border-black hover:bg-neutral-800';

  const renderMadeWith = (label: string) => {
    const heart = label.includes('❤️') ? '❤️' : label.includes('❤') ? '❤' : label.includes('♥') ? '♥' : null;
    if (!heart) return label;
    const [before, ...rest] = label.split(heart);
    return (
      <>
        {before}
        <span style={{ color: '#DC2626' }} aria-label="love">&#x2764;&#xFE0E;</span>
        {rest.join(heart)}
      </>
    );
  };

  return (
    <div
      className="fixed inset-0 z-50 bg-black/50 flex items-center justify-center p-4"
      role="dialog"
      aria-modal="true"
      aria-labelledby="nufolio-about-title"
      onClick={onClose}
    >
      <div
        className={`border-[1.5px] max-w-md w-full rounded-none font-eink ${surface}`}
        onClick={(e) => e.stopPropagation()}
      >
        <div className={`px-5 py-3.5 border-b flex items-center justify-between ${divider}`}>
          <h2 id="nufolio-about-title" className="text-sm font-bold tracking-tight">
            {tr.about_title}
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label={tr.btn_close}
            className={`p-1 border rounded-none transition-colors cursor-pointer ${iconBtn}`}
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 space-y-4">
          <div className="flex items-start gap-4">
            <img
              src="/icon.png"
              alt="Nufolio Newfoundland dog book cover icon"
              referrerPolicy="no-referrer"
              className="w-16 h-16 border border-current object-contain bg-white shrink-0"
            />
            <div>
              <h3 className="text-sm font-bold">Nufolio - EPUB Metadata &amp; Cover Editor</h3>
              <p className={`text-xs font-mono tabular-nums mt-0.5 ${muted}`}>
                {tr.label_version} 0.0.7 (MIT License)
              </p>
              <p className={`text-xs mt-1.5 leading-relaxed ${muted}`}>
                Native macOS, Windows &amp; Linux Rust GUI (eframe/egui) with Nuflow&apos;s E-Ink
                Bitter Pro typography, 44 languages, Sigil-compatible EPUB 2 &amp; 3 editing,
                and lazy streaming saves (media stored, text DEFLATE level 9).
              </p>
            </div>
          </div>

          <div className={`pt-3 border-t space-y-2 text-xs ${divider}`}>
            <div className="flex items-center justify-between gap-4">
              <span className="font-bold">{tr.label_website}</span>
              <a
                href="https://RustedNewfie.github.io"
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 hover:underline"
              >
                <span>RustedNewfie.github.io</span>
                <ExternalLink className="w-3 h-3" />
              </a>
            </div>
            <div className="flex items-center justify-between gap-4">
              <span className="font-bold">{tr.label_email}</span>
              <a
                href="mailto:RustedNewfie@iCloud.com"
                className="inline-flex items-center gap-1 hover:underline"
              >
                <span>RustedNewfie@iCloud.com</span>
                <Mail className="w-3 h-3" />
              </a>
            </div>
            <div className="flex items-center justify-between gap-4">
              <span className="font-bold">{tr.label_icons_credit}</span>
              <a
                href="https://lucide.dev"
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 hover:underline"
              >
                <span>Lucide Icons (ISC)</span>
                <ExternalLink className="w-3 h-3" />
              </a>
            </div>
            <div className="flex items-center justify-between gap-4">
              <span className="font-bold">Metadata Spec</span>
              <a
                href="https://github.com/Sigil-Ebook/Sigil"
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 hover:underline"
              >
                <span>Sigil-Ebook/Sigil</span>
                <ExternalLink className="w-3 h-3" />
              </a>
            </div>
          </div>

          <div className={`pt-3 border-t flex items-center justify-between ${divider}`}>
            <p className={`text-xs ${muted}`}>{renderMadeWith(tr.label_made_with)}</p>
            <button
              type="button"
              onClick={onClose}
              className={`px-4 py-1.5 text-xs font-bold border rounded-none transition-colors cursor-pointer whitespace-nowrap shrink-0 ${primaryBtn}`}
            >
              {tr.btn_close}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
