import { ChevronDown, Languages, Moon, SlidersHorizontal, Sun, X } from 'lucide-react';
import { useState } from 'react';
import { FlagIcon } from './FlagIcon';
import { DEFAULT_PREFS, type Prefs } from './epubEngine';
import { LANGUAGES, detectSystemLanguage, getTranslations } from './i18n';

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

  if (!open) return null;

  const isDark = prefs.theme === 'dark';
  const tr = getTranslations(prefs.language);
  const currentLang = LANGUAGES.find((l) => l.code === prefs.language) ?? LANGUAGES[0];

  const surface = isDark
    ? 'bg-black text-white border-white'
    : 'bg-white text-black border-black';
  const divider = isDark ? 'border-white/25' : 'border-black/20';
  const muted = isDark ? 'text-neutral-300' : 'text-neutral-700';
  const secondaryBtn = isDark
    ? 'bg-black text-white border-white hover:bg-neutral-800'
    : 'bg-white text-black border-black hover:bg-neutral-200';
  const primaryBtn = isDark
    ? 'bg-white text-black border-white hover:bg-neutral-200'
    : 'bg-black text-white border-black hover:bg-neutral-800';
  const menuBg = isDark
    ? 'bg-black text-white border-white'
    : 'bg-white text-black border-black';

  return (
    <div
      className="fixed inset-0 z-50 bg-black/50 flex items-center justify-center p-4"
      role="dialog"
      aria-modal="true"
      aria-labelledby="nufolio-settings-title"
      onClick={() => {
        setLangMenuOpen(false);
        onClose();
      }}
    >
      <div
        className={`border-[1.5px] max-w-lg w-full rounded-none font-eink ${surface}`}
        onClick={(e) => e.stopPropagation()}
      >
        <div className={`px-5 py-3.5 border-b flex items-center justify-between ${divider}`}>
          <h2 id="nufolio-settings-title" className="text-sm font-bold tracking-tight">
            {tr.settings_title}
          </h2>
          <button
            type="button"
            onClick={() => {
              setLangMenuOpen(false);
              onClose();
            }}
            aria-label={tr.btn_close}
            className={`p-1 border rounded-none transition-colors cursor-pointer ${secondaryBtn}`}
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 space-y-5">
          {/* Language Selector (44 languages with flags, mirroring Nuflow) */}
          <div className="space-y-2">
            <h3 className="text-sm font-bold flex items-center gap-2">
              <Languages className="w-4 h-4" />
              <span>{tr.settings_lang_heading}</span>
            </h3>
            <p className={`text-xs ${muted}`}>{tr.settings_lang_desc}</p>

            <div className="flex flex-wrap items-center gap-2.5 pt-1 relative">
              <span className="text-xs font-bold whitespace-nowrap">
                {tr.label_app_language}
              </span>
              <div className="relative">
                <button
                  type="button"
                  title={tr.tooltip_app_language}
                  onClick={() => setLangMenuOpen((v) => !v)}
                  className={`min-w-[220px] px-3 py-1.5 text-xs border rounded-none flex items-center justify-between gap-2 cursor-pointer transition-colors ${secondaryBtn}`}
                >
                  <span className="inline-flex items-center gap-2">
                    <FlagIcon code={currentLang.code} />
                    <span>{currentLang.nativeName}</span>
                  </span>
                  <ChevronDown className="w-3.5 h-3.5 shrink-0" />
                </button>

                {langMenuOpen && (
                  <div
                    role="listbox"
                    aria-label={tr.label_app_language}
                    className={`absolute left-0 top-full mt-1 w-[240px] max-h-[260px] overflow-y-auto border-[1.5px] z-20 ${menuBg}`}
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
                          className={`w-full px-3 py-1.5 text-xs text-left flex items-center gap-2 cursor-pointer transition-colors ${
                            selected
                              ? isDark
                                ? 'bg-white text-black font-bold'
                                : 'bg-black text-white font-bold'
                              : isDark
                                ? 'hover:bg-neutral-800 text-white'
                                : 'hover:bg-neutral-100 text-black'
                          }`}
                        >
                          <FlagIcon code={lang.code} />
                          <span className="flex-1 truncate">{lang.nativeName}</span>
                          <span
                            className={`text-[10px] font-mono uppercase ${
                              selected
                                ? isDark
                                  ? 'text-neutral-700'
                                  : 'text-neutral-300'
                                : muted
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
          <div className={`pt-4 border-t space-y-2.5 ${divider}`}>
            <h3 className="text-sm font-bold flex items-center gap-2">
              {isDark ? <Moon className="w-4 h-4" /> : <Sun className="w-4 h-4" />}
              <span>{tr.appearance_heading}</span>
            </h3>
            <p className={`text-xs ${muted}`}>{tr.appearance_desc}</p>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 pt-1">
              <button
                type="button"
                onClick={() => onChange({ ...prefs, theme: 'light' })}
                className={`px-3 py-2 text-xs font-bold border rounded-none flex items-center justify-center gap-2 transition-colors cursor-pointer whitespace-nowrap ${
                  prefs.theme === 'light' ? primaryBtn : secondaryBtn
                }`}
              >
                <span className="truncate">{tr.theme_light_label}</span>
              </button>
              <button
                type="button"
                onClick={() => onChange({ ...prefs, theme: 'dark' })}
                className={`px-3 py-2 text-xs font-bold border rounded-none flex items-center justify-center gap-2 transition-colors cursor-pointer whitespace-nowrap ${
                  prefs.theme === 'dark' ? primaryBtn : secondaryBtn
                }`}
              >
                <span className="truncate">{tr.theme_dark_label}</span>
              </button>
            </div>
          </div>

          {/* EPUB Save Behavior */}
          <div className={`pt-4 border-t space-y-3 ${divider}`}>
            <h3 className="text-sm font-bold flex items-center gap-2">
              <SlidersHorizontal className="w-4 h-4" />
              <span>{tr.heading_save_behavior}</span>
            </h3>

            <label className="flex items-start gap-2.5 text-xs cursor-pointer">
              <input
                type="checkbox"
                checked={prefs.autoUpdateModified}
                onChange={(e) =>
                  onChange({ ...prefs, autoUpdateModified: e.target.checked })
                }
                className="mt-0.5 accent-current w-4 h-4 shrink-0"
              />
              <span>
                <span className="font-bold block">Auto-update dcterms:modified on save</span>
                <span className={muted}>
                  Refreshes the mandatory EPUB 3 UTC timestamp (YYYY-MM-DDThh:mm:ssZ) each
                  time you save.
                </span>
              </span>
            </label>

            <label className="flex items-start gap-2.5 text-xs cursor-pointer">
              <input
                type="checkbox"
                checked={prefs.writeEpub2CoverMeta}
                onChange={(e) =>
                  onChange({ ...prefs, writeEpub2CoverMeta: e.target.checked })
                }
                className="mt-0.5 accent-current w-4 h-4 shrink-0"
              />
              <span>
                <span className="font-bold block">
                  Write EPUB 2 &lt;meta name=&quot;cover&quot;&gt; fallback
                </span>
                <span className={muted}>
                  Also emits legacy cover metadata alongside EPUB 3 properties=&quot;cover-image&quot;
                  for older e-readers and Sigil parity.
                </span>
              </span>
            </label>
          </div>

          <div className={`pt-4 border-t flex flex-wrap items-center justify-between gap-2 ${divider}`}>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={onSaveDefault}
                className={`px-4 py-1.5 text-xs font-bold border rounded-none transition-colors cursor-pointer whitespace-nowrap ${primaryBtn}`}
              >
                {tr.btn_save_default}
              </button>
              <button
                type="button"
                onClick={() =>
                  onChange({ ...DEFAULT_PREFS, language: detectSystemLanguage() })
                }
                className={`px-4 py-1.5 text-xs border rounded-none transition-colors cursor-pointer whitespace-nowrap ${secondaryBtn}`}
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
              className={`px-4 py-1.5 text-xs border rounded-none transition-colors cursor-pointer whitespace-nowrap ${secondaryBtn}`}
            >
              {tr.btn_close}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
