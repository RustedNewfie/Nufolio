import { useEffect, useState } from 'react';
import { Check, ChevronDown, Languages, Moon, SlidersHorizontal, Sun, X } from 'lucide-react';
import { FlagIcon } from './FlagIcon';
import { DEFAULT_PREFS, type Prefs } from './epubEngine';
import { LANGUAGES, detectSystemLanguage, getTranslations } from './i18n';
import { getEInkTokens } from './themeTokens';

interface SettingsModalProps {
  open: boolean;
  prefs: Prefs;
  onChange: (next: Prefs) => void;
  onSaveDefault: () => void;
  onClose: () => void;
}

export function SettingsModal({
  open,
  prefs,
  onChange,
  onSaveDefault,
  onClose,
}: SettingsModalProps) {
  const [langMenuOpen, setLangMenuOpen] = useState(false);
  const [savedNotice, setSavedNotice] = useState(false);

  useEffect(() => {
    if (!open) {
      setLangMenuOpen(false);
      return;
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        if (langMenuOpen) setLangMenuOpen(false);
        else onClose();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, langMenuOpen, onClose]);

  if (!open) return null;

  const isDark = prefs.theme === 'dark';
  const tr = getTranslations(prefs.language);
  const currentLang = LANGUAGES.find((l) => l.code === prefs.language) ?? LANGUAGES[0];
  const { frameClass, dividerClass, mutedClass, secondaryBtn, primaryBtn } =
    getEInkTokens(isDark);

  const handleSaveDefaultClick = () => {
    onSaveDefault();
    setSavedNotice(true);
    window.setTimeout(() => setSavedNotice(false), 1600);
  };

  return (
    <div
      className="fixed inset-0 z-50 bg-black/55 flex items-center justify-center p-4 ui-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="nufolio-settings-title"
      onClick={() => {
        setLangMenuOpen(false);
        onClose();
      }}
    >
      <div
        className={`border-[1.5px] max-w-lg w-full rounded-none font-eink ui-modal-card ${frameClass}`}
        onClick={(e) => e.stopPropagation()}
      >
        <div className={`px-5 py-3.5 border-b flex items-center justify-between ${dividerClass}`}>
          <h2 id="nufolio-settings-title" className="text-base font-bold tracking-tight">
            {tr.settings_title}
          </h2>
          <button
            type="button"
            onClick={() => {
              setLangMenuOpen(false);
              onClose();
            }}
            aria-label={tr.btn_close}
            className={`inline-flex items-center justify-center w-8 h-8 border rounded-none cursor-pointer ${secondaryBtn}`}
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 space-y-5">
          {/* Language Selector (44 languages with flags) */}
          <div className="space-y-2">
            <h3 className="text-sm font-bold flex items-center gap-2">
              <Languages className="w-4 h-4 shrink-0" aria-hidden="true" />
              <span>{tr.settings_lang_heading}</span>
            </h3>
            <p className={`text-xs leading-relaxed ${mutedClass}`}>{tr.settings_lang_desc}</p>

            <div className="flex flex-wrap items-center gap-3 pt-1 relative">
              <span className="text-xs font-bold whitespace-nowrap">
                {tr.label_app_language}
              </span>
              <div className="relative">
                <button
                  type="button"
                  title={tr.tooltip_app_language}
                  aria-expanded={langMenuOpen}
                  aria-haspopup="listbox"
                  onClick={() => setLangMenuOpen((v) => !v)}
                  className={`min-w-[230px] px-3 py-2 min-h-[38px] text-xs font-bold border rounded-none flex items-center justify-between gap-2 cursor-pointer ${secondaryBtn}`}
                >
                  <span className="inline-flex items-center gap-2">
                    <FlagIcon code={currentLang.code} />
                    <span>{currentLang.nativeName}</span>
                  </span>
                  <ChevronDown
                    className={`w-4 h-4 shrink-0 transition-transform duration-150 ${
                      langMenuOpen ? 'rotate-180' : ''
                    }`}
                  />
                </button>

                {langMenuOpen && (
                  <div
                    role="listbox"
                    aria-label={tr.label_app_language}
                    className={`absolute left-0 top-full mt-1 w-[250px] max-h-[260px] overflow-y-auto border-[1.5px] z-20 ui-panel-in ${frameClass}`}
                  >
                    {LANGUAGES.map((lang) => {
                      const selected = lang.code === prefs.language;
                      return (
                        <button
                          key={lang.code}
                          type="button"
                          role="option"
                          aria-selected={selected}
                          onClick={() => {
                            onChange({ ...prefs, language: lang.code });
                            setLangMenuOpen(false);
                          }}
                          className={`w-full px-3 py-2 text-xs text-left flex items-center gap-2.5 cursor-pointer transition-colors ui-focus ${
                            selected
                              ? isDark
                                ? 'bg-white text-black font-bold'
                                : 'bg-black text-white font-bold'
                              : isDark
                                ? 'hover:bg-neutral-900 text-white'
                                : 'hover:bg-neutral-100 text-black'
                          }`}
                        >
                          <FlagIcon code={lang.code} />
                          <span className="flex-1 truncate">{lang.nativeName}</span>
                          <span
                            className={`text-xs font-mono uppercase ${
                              selected
                                ? isDark
                                  ? 'text-neutral-700'
                                  : 'text-neutral-300'
                                : mutedClass
                            }`}
                          >
                            {lang.code}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>
            </div>
          </div>

          {/* Appearance & Dual E-Ink Themes */}
          <div className={`pt-4 border-t space-y-2.5 ${dividerClass}`}>
            <h3 className="text-sm font-bold flex items-center gap-2">
              {isDark ? <Moon className="w-4 h-4 shrink-0" /> : <Sun className="w-4 h-4 shrink-0" />}
              <span>{tr.appearance_heading}</span>
            </h3>
            <p className={`text-xs leading-relaxed ${mutedClass}`}>{tr.appearance_desc}</p>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 pt-1">
              <button
                type="button"
                onClick={() => onChange({ ...prefs, theme: 'light' })}
                className={`px-3 py-2 min-h-[38px] text-xs font-bold border rounded-none flex items-center justify-center gap-2 cursor-pointer whitespace-nowrap ${
                  prefs.theme === 'light' ? primaryBtn : secondaryBtn
                }`}
              >
                <span className="truncate">{tr.theme_light_label}</span>
              </button>
              <button
                type="button"
                onClick={() => onChange({ ...prefs, theme: 'dark' })}
                className={`px-3 py-2 min-h-[38px] text-xs font-bold border rounded-none flex items-center justify-center gap-2 cursor-pointer whitespace-nowrap ${
                  prefs.theme === 'dark' ? primaryBtn : secondaryBtn
                }`}
              >
                <span className="truncate">{tr.theme_dark_label}</span>
              </button>
            </div>
          </div>

          {/* EPUB Save Behavior with Spring Switches */}
          <div className={`pt-4 border-t space-y-3.5 ${dividerClass}`}>
            <h3 className="text-sm font-bold flex items-center gap-2">
              <SlidersHorizontal className="w-4 h-4 shrink-0" aria-hidden="true" />
              <span>{tr.heading_save_behavior}</span>
            </h3>

            <div className="flex items-start justify-between gap-4">
              <div className="text-xs leading-relaxed">
                <span className="font-bold block">Auto-update dcterms:modified on save</span>
                <span className={mutedClass}>
                  Refreshes the mandatory EPUB 3 UTC timestamp each time you save.
                </span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={prefs.autoUpdateModified}
                aria-label="Auto-update dcterms:modified on save"
                onClick={() =>
                  onChange({ ...prefs, autoUpdateModified: !prefs.autoUpdateModified })
                }
                className={`relative w-11 h-6 border shrink-0 cursor-pointer transition-colors ui-focus ${
                  prefs.autoUpdateModified
                    ? isDark
                      ? 'bg-white border-white'
                      : 'bg-black border-black'
                    : isDark
                      ? 'bg-black border-white/60'
                      : 'bg-white border-black/60'
                }`}
              >
                <span
                  className={`block w-4 h-4 ui-switch-thumb ${
                    prefs.autoUpdateModified
                      ? isDark
                        ? 'bg-black translate-x-[22px]'
                        : 'bg-white translate-x-[22px]'
                      : isDark
                        ? 'bg-white translate-x-[3px]'
                        : 'bg-black translate-x-[3px]'
                  }`}
                />
              </button>
            </div>

            <div className="flex items-start justify-between gap-4">
              <div className="text-xs leading-relaxed">
                <span className="font-bold block">
                  Write EPUB 2 &lt;meta name=&quot;cover&quot;&gt; fallback
                </span>
                <span className={mutedClass}>
                  Emits legacy cover metadata alongside EPUB 3 properties=&quot;cover-image&quot;.
                </span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={prefs.writeEpub2CoverMeta}
                aria-label="Write EPUB 2 cover fallback"
                onClick={() =>
                  onChange({ ...prefs, writeEpub2CoverMeta: !prefs.writeEpub2CoverMeta })
                }
                className={`relative w-11 h-6 border shrink-0 cursor-pointer transition-colors ui-focus ${
                  prefs.writeEpub2CoverMeta
                    ? isDark
                      ? 'bg-white border-white'
                      : 'bg-black border-black'
                    : isDark
                      ? 'bg-black border-white/60'
                      : 'bg-white border-black/60'
                }`}
              >
                <span
                  className={`block w-4 h-4 ui-switch-thumb ${
                    prefs.writeEpub2CoverMeta
                      ? isDark
                        ? 'bg-black translate-x-[22px]'
                        : 'bg-white translate-x-[22px]'
                      : isDark
                        ? 'bg-white translate-x-[3px]'
                        : 'bg-black translate-x-[3px]'
                  }`}
                />
              </button>
            </div>
          </div>

          <div className={`pt-4 border-t flex flex-wrap items-center justify-between gap-3 ${dividerClass}`}>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={handleSaveDefaultClick}
                className={`inline-flex items-center gap-1.5 px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer whitespace-nowrap ${primaryBtn}`}
              >
                {savedNotice && <Check className="w-3.5 h-3.5 ui-pop" />}
                <span>{savedNotice ? tr.msg_saved_defaults : tr.btn_save_default}</span>
              </button>
              <button
                type="button"
                onClick={() =>
                  onChange({ ...DEFAULT_PREFS, language: detectSystemLanguage() })
                }
                className={`px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer whitespace-nowrap ${secondaryBtn}`}
              >
                {tr.btn_reset_defaults}
              </button>
            </div>
            <button
              type="button"
              onClick={() => {
                setLangMenuOpen(false);
                onClose();
              }}
              className={`px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer whitespace-nowrap ${secondaryBtn}`}
            >
              {tr.btn_close}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
