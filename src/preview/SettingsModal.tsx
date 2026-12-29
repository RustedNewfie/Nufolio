import { useCallback, useEffect, useId, useRef, useState } from 'react';
import { Check, ChevronDown, Languages, Moon, SlidersHorizontal, Sun, X } from 'lucide-react';
import { FlagIcon } from './FlagIcon';
import { DEFAULT_PREFS, type Prefs } from './epubEngine';
import { LANGUAGES, detectSystemLanguage, getPreviewUiText, getTranslations } from './i18n';
import { useModalFocusTrap } from './modalA11y';
import { getEInkTokens } from './themeTokens';

interface SettingsModalProps {
  open: boolean;
  prefs: Prefs;
  onChange: (next: Prefs) => void;
  onSaveDefault: (next: Prefs) => void;
  onResetDefaults?: (next: Prefs) => void;
  onClose: () => void;
}

export function SettingsModal({
  open,
  prefs,
  onChange,
  onSaveDefault,
  onResetDefaults,
  onClose,
}: SettingsModalProps) {
  const [langMenuOpen, setLangMenuOpen] = useState(false);
  const [activeLangIdx, setActiveLangIdx] = useState(() =>
    Math.max(0, LANGUAGES.findIndex((l) => l.code === prefs.language)),
  );
  const [savedNotice, setSavedNotice] = useState<'saved' | 'reset' | null>(null);
  const snapshotRef = useRef<Prefs | null>(null);
  const committedRef = useRef(false);
  const prevOpenRef = useRef(false);
  const langBoxRef = useRef<HTMLDivElement | null>(null);
  const langButtonRef = useRef<HTMLButtonElement | null>(null);
  const listboxRef = useRef<HTMLDivElement | null>(null);
  const typeaheadRef = useRef<{ buffer: string; timer: number | null }>({ buffer: '', timer: null });

  const dialogRef = useRef<HTMLDivElement | null>(null);
  const savedTimerRef = useRef<number | null>(null);

  const langLabelId = useId();
  const langBtnId = useId();
  const listboxId = useId();
  const autoModLabelId = useId();
  const coverFbLabelId = useId();

  // UX-07: snapshot on open; closing without saving reverts live preview changes.
  useEffect(() => {
    if (open && !prevOpenRef.current) {
      snapshotRef.current = prefs;
      committedRef.current = false;
      setActiveLangIdx(Math.max(0, LANGUAGES.findIndex((l) => l.code === prefs.language)));
    } else if (!open && prevOpenRef.current) {
      snapshotRef.current = null;
      committedRef.current = false;
      setLangMenuOpen(false);
      setSavedNotice(null);
      if (savedTimerRef.current !== null) {
        window.clearTimeout(savedTimerRef.current);
        savedTimerRef.current = null;
      }
    }
    prevOpenRef.current = open;
  }, [open, prefs]);

  useEffect(() => {
    return () => {
      if (savedTimerRef.current !== null) {
        window.clearTimeout(savedTimerRef.current);
      }
      if (typeaheadRef.current.timer !== null) {
        window.clearTimeout(typeaheadRef.current.timer);
      }
    };
  }, []);

  // UX-06 / UX2-05: close dropdown on outside pointerdown & scroll active item into view.
  useEffect(() => {
    if (!langMenuOpen) return;
    const onPointerDown = (e: PointerEvent) => {
      if (langBoxRef.current && !langBoxRef.current.contains(e.target as Node)) {
        setLangMenuOpen(false);
      }
    };
    window.addEventListener('pointerdown', onPointerDown);
    return () => window.removeEventListener('pointerdown', onPointerDown);
  }, [langMenuOpen]);

  useEffect(() => {
    if (!langMenuOpen || !listboxRef.current) return;
    const activeCode = LANGUAGES[activeLangIdx]?.code;
    if (!activeCode) return;
    const el = listboxRef.current.querySelector<HTMLElement>(
      `[data-lang-option="${activeCode}"]`,
    );
    el?.scrollIntoView({ block: 'nearest' });
  }, [langMenuOpen, activeLangIdx]);

  const handleClose = useCallback(() => {
    setLangMenuOpen(false);
    if (!committedRef.current && snapshotRef.current) {
      const snap = snapshotRef.current;
      const changed =
        snap.language !== prefs.language ||
        snap.theme !== prefs.theme ||
        snap.autoUpdateModified !== prefs.autoUpdateModified ||
        snap.writeEpub2CoverMeta !== prefs.writeEpub2CoverMeta;
      if (changed) {
        onChange(snap);
      }
    }
    onClose();
  }, [onChange, onClose, prefs]);

  const handleEscape = useCallback(() => {
    if (langMenuOpen) {
      setLangMenuOpen(false);
      langButtonRef.current?.focus();
    } else {
      handleClose();
    }
  }, [langMenuOpen, handleClose]);

  useModalFocusTrap(open, dialogRef, handleEscape);

  if (!open) return null;

  const isDark = prefs.theme === 'dark';
  const tr = getTranslations(prefs.language);
  const ui = getPreviewUiText(prefs.language);
  const currentLang = LANGUAGES.find((l) => l.code === prefs.language) ?? LANGUAGES[0];
  const { frameClass, dividerClass, mutedClass, secondaryBtn, primaryBtn } =
    getEInkTokens(isDark);

  const selectLanguageAt = (idx: number) => {
    const lang = LANGUAGES[idx];
    if (!lang) return;
    setActiveLangIdx(idx);
    onChange({ ...prefs, language: lang.code });
    setLangMenuOpen(false);
    langButtonRef.current?.focus();
  };

  const handleLangKeyDown = (e: React.KeyboardEvent) => {
    if (!langMenuOpen) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        setActiveLangIdx(Math.max(0, LANGUAGES.findIndex((l) => l.code === prefs.language)));
        setLangMenuOpen(true);
      }
      return;
    }

    if (e.key === 'ArrowDown') {
      e.preventDefault();
      setActiveLangIdx((i) => (i + 1) % LANGUAGES.length);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setActiveLangIdx((i) => (i - 1 + LANGUAGES.length) % LANGUAGES.length);
    } else if (e.key === 'Home') {
      e.preventDefault();
      setActiveLangIdx(0);
    } else if (e.key === 'End') {
      e.preventDefault();
      setActiveLangIdx(LANGUAGES.length - 1);
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      selectLanguageAt(activeLangIdx);
    } else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
      const ta = typeaheadRef.current;
      ta.buffer += e.key.toLowerCase();
      if (ta.timer !== null) window.clearTimeout(ta.timer);
      ta.timer = window.setTimeout(() => {
        ta.buffer = '';
        ta.timer = null;
      }, 600);
      const match = LANGUAGES.findIndex(
        (l) =>
          l.nativeName.toLowerCase().startsWith(ta.buffer) ||
          l.code.toLowerCase().startsWith(ta.buffer),
      );
      if (match >= 0) setActiveLangIdx(match);
    }
  };

  const handleSaveDefaultClick = () => {
    committedRef.current = true;
    snapshotRef.current = prefs;
    onSaveDefault(prefs);
    setSavedNotice('saved');
    if (savedTimerRef.current !== null) window.clearTimeout(savedTimerRef.current);
    savedTimerRef.current = window.setTimeout(() => {
      setSavedNotice(null);
      savedTimerRef.current = null;
    }, 1600);
  };

  const handleResetDefaultsClick = () => {
    const resetPrefs: Prefs = { ...DEFAULT_PREFS, language: detectSystemLanguage() };
    committedRef.current = true;
    snapshotRef.current = resetPrefs;
    setActiveLangIdx(Math.max(0, LANGUAGES.findIndex((l) => l.code === resetPrefs.language)));
    onChange(resetPrefs);
    if (onResetDefaults) {
      onResetDefaults(resetPrefs);
    } else {
      onSaveDefault(resetPrefs);
    }
    setSavedNotice('reset');
    if (savedTimerRef.current !== null) window.clearTimeout(savedTimerRef.current);
    savedTimerRef.current = window.setTimeout(() => {
      setSavedNotice(null);
      savedTimerRef.current = null;
    }, 1600);
  };

  const activeOptionId = LANGUAGES[activeLangIdx]
    ? `${listboxId}-opt-${LANGUAGES[activeLangIdx].code}`
    : undefined;

  return (
    <div
      className="fixed inset-0 z-50 bg-black/55 flex items-center justify-center p-4 ui-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="nufolio-settings-title"
      onClick={handleClose}
    >
      <div
        ref={dialogRef}
        tabIndex={-1}
        className={`border-[1.5px] max-w-[640px] w-full max-h-[90vh] overflow-y-auto rounded-none font-eink ui-modal-card ${frameClass}`}
        onClick={(e) => e.stopPropagation()}
      >
        <div className={`px-5 py-3.5 border-b flex items-center justify-between sticky top-0 z-10 ${frameClass} ${dividerClass}`}>
          <h2 id="nufolio-settings-title" className="text-base font-bold tracking-tight">
            {tr.settings_title}
          </h2>
          <button
            type="button"
            onClick={handleClose}
            aria-label={tr.btn_close}
            className={`inline-flex items-center justify-center w-8 h-8 border rounded-none cursor-pointer ${secondaryBtn}`}
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 space-y-5">
          {/* Language Selector (44 languages with flags & full keyboard combobox UX) */}
          <div className="space-y-2">
            <h3 className="text-sm font-bold flex items-center gap-2">
              <Languages className="w-4 h-4 shrink-0" aria-hidden="true" />
              <span>{tr.settings_lang_heading}</span>
            </h3>
            <p className={`text-xs leading-relaxed ${mutedClass}`}>{tr.settings_lang_desc}</p>

            <div className="flex flex-wrap items-center gap-3 pt-1 relative">
              <label
                id={langLabelId}
                htmlFor={langBtnId}
                className="text-xs font-bold whitespace-nowrap cursor-pointer"
              >
                {tr.label_app_language}
              </label>
              <div
                ref={langBoxRef}
                className="relative"
                onBlur={(e) => {
                  if (langMenuOpen && !e.currentTarget.contains(e.relatedTarget as Node | null)) {
                    setLangMenuOpen(false);
                  }
                }}
              >
                <button
                  id={langBtnId}
                  ref={langButtonRef}
                  type="button"
                  role="combobox"
                  title={tr.tooltip_app_language}
                  aria-expanded={langMenuOpen}
                  aria-haspopup="listbox"
                  aria-controls={listboxId}
                  aria-activedescendant={langMenuOpen ? activeOptionId : undefined}
                  aria-labelledby={langLabelId}
                  onKeyDown={handleLangKeyDown}
                  onClick={() => {
                    setLangMenuOpen((v) => {
                      if (!v) {
                        setActiveLangIdx(
                          Math.max(0, LANGUAGES.findIndex((l) => l.code === prefs.language)),
                        );
                      }
                      return !v;
                    });
                  }}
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
                    ref={listboxRef}
                    id={listboxId}
                    role="listbox"
                    tabIndex={-1}
                    aria-label={tr.label_app_language}
                    onKeyDown={handleLangKeyDown}
                    className={`absolute left-0 top-full mt-1 w-[250px] max-h-[260px] overflow-y-auto border-[1.5px] z-20 ui-panel-in ${frameClass}`}
                  >
                    {LANGUAGES.map((lang, idx) => {
                      const selected = lang.code === prefs.language;
                      const isActive = idx === activeLangIdx;
                      return (
                        <button
                          key={lang.code}
                          id={`${listboxId}-opt-${lang.code}`}
                          data-lang-option={lang.code}
                          type="button"
                          role="option"
                          tabIndex={-1}
                          aria-selected={selected}
                          onMouseEnter={() => setActiveLangIdx(idx)}
                          onClick={() => selectLanguageAt(idx)}
                          className={`w-full px-3 py-2 text-xs text-left flex items-center gap-2.5 cursor-pointer transition-colors ui-focus ${
                            selected
                              ? isDark
                                ? 'bg-white text-black font-bold'
                                : 'bg-black text-white font-bold'
                              : isActive
                                ? isDark
                                  ? 'bg-neutral-800 text-white'
                                  : 'bg-neutral-200 text-black'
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
            <div
              role="group"
              aria-label={tr.appearance_heading}
              className="grid grid-cols-1 sm:grid-cols-2 gap-3 pt-1"
            >
              <button
                type="button"
                aria-pressed={prefs.theme === 'light'}
                onClick={() => onChange({ ...prefs, theme: 'light' })}
                className={`px-3 py-2 min-h-[38px] text-xs font-bold border rounded-none flex items-center justify-center gap-2 cursor-pointer whitespace-nowrap ${
                  prefs.theme === 'light' ? primaryBtn : secondaryBtn
                }`}
              >
                <span className="truncate">{tr.theme_light_label}</span>
              </button>
              <button
                type="button"
                aria-pressed={prefs.theme === 'dark'}
                onClick={() => onChange({ ...prefs, theme: 'dark' })}
                className={`px-3 py-2 min-h-[38px] text-xs font-bold border rounded-none flex items-center justify-center gap-2 cursor-pointer whitespace-nowrap ${
                  prefs.theme === 'dark' ? primaryBtn : secondaryBtn
                }`}
              >
                <span className="truncate">{tr.theme_dark_label}</span>
              </button>
            </div>
          </div>

          {/* EPUB Save Behavior with Full-Row Clickable Switches */}
          <div className={`pt-4 border-t space-y-3.5 ${dividerClass}`}>
            <h3 className="text-sm font-bold flex items-center gap-2">
              <SlidersHorizontal className="w-4 h-4 shrink-0" aria-hidden="true" />
              <span>{tr.heading_save_behavior}</span>
            </h3>

            <label
              htmlFor={autoModLabelId}
              className="flex items-start justify-between gap-4 cursor-pointer"
            >
              <span className="text-xs leading-relaxed font-bold">
                {tr.settings_auto_modified}
              </span>
              <button
                id={autoModLabelId}
                type="button"
                role="switch"
                aria-checked={prefs.autoUpdateModified}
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
            </label>

            <label
              htmlFor={coverFbLabelId}
              className="flex items-start justify-between gap-4 cursor-pointer"
            >
              <span className="text-xs leading-relaxed font-bold">
                {tr.settings_cover_fallback}
              </span>
              <button
                id={coverFbLabelId}
                type="button"
                role="switch"
                aria-checked={prefs.writeEpub2CoverMeta}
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
            </label>
          </div>

          <div className={`pt-4 border-t flex flex-wrap items-center justify-between gap-3 ${dividerClass}`}>
            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={handleSaveDefaultClick}
                className={`inline-flex items-center gap-1.5 px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer whitespace-nowrap ${primaryBtn}`}
              >
                {savedNotice === 'saved' && <Check className="w-3.5 h-3.5 ui-pop" aria-hidden="true" />}
                <span>{savedNotice === 'saved' ? tr.msg_saved_defaults : tr.btn_save_default}</span>
              </button>
              <button
                type="button"
                onClick={handleResetDefaultsClick}
                className={`inline-flex items-center gap-1.5 px-4 py-2 min-h-[38px] text-xs font-bold border rounded-none cursor-pointer whitespace-nowrap ${secondaryBtn}`}
              >
                {savedNotice === 'reset' && <Check className="w-3.5 h-3.5 ui-pop" aria-hidden="true" />}
                <span>{savedNotice === 'reset' ? ui.defaultsReset : tr.btn_reset_defaults}</span>
              </button>
            </div>
            <button
              type="button"
              onClick={handleClose}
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
