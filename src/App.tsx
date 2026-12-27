import { useEffect, useRef, useState } from 'react';
import { Check, Code2, Download, Palette } from 'lucide-react';
import { AboutModal } from './preview/AboutModal';
import { EInkEditorPreview } from './preview/EInkEditorPreview';
import { SettingsModal } from './preview/SettingsModal';
import { SourceExplorerView } from './preview/SourceExplorerView';
import { type Prefs, loadPrefs, savePrefs } from './preview/epubEngine';
import { getPreviewUiText, getTranslations } from './preview/i18n';
import { downloadRustSourceArchive } from './preview/rustFiles';

export default function App() {
  const [activeTab, setActiveTab] = useState<'preview' | 'source'>('preview');
  const [sourceVisited, setSourceVisited] = useState(false);
  const [prefs, setPrefs] = useState<Prefs>(() => loadPrefs());
  const [showSettings, setShowSettings] = useState(false);
  const [showAbout, setShowAbout] = useState(false);
  const [downloading, setDownloading] = useState(false);
  const [downloaded, setDownloaded] = useState(false);
  const [statusNotice, setStatusNotice] = useState<{
    id: number;
    kind?: 'success' | 'error';
    text: string;
  } | null>(null);
  const downloadedTimerRef = useRef<number | null>(null);

  const isDark = prefs.theme === 'dark';
  const tr = getTranslations(prefs.language);
  const ui = getPreviewUiText(prefs.language);

  useEffect(() => {
    document.documentElement.classList.toggle('dark', isDark);
  }, [isDark]);

  useEffect(() => {
    document.documentElement.lang = prefs.language;
  }, [prefs.language]);

  useEffect(() => {
    return () => {
      if (downloadedTimerRef.current !== null) {
        window.clearTimeout(downloadedTimerRef.current);
      }
    };
  }, []);

  const updatePrefs = (next: Prefs) => {
    setPrefs(next);
    savePrefs(next);
  };

  const handleDownloadSource = async () => {
    setDownloading(true);
    try {
      await downloadRustSourceArchive();
      setDownloaded(true);
      if (downloadedTimerRef.current !== null) {
        window.clearTimeout(downloadedTimerRef.current);
      }
      downloadedTimerRef.current = window.setTimeout(() => {
        setDownloaded(false);
        downloadedTimerRef.current = null;
      }, 1800);
    } catch (err) {
      setDownloaded(false);
      setStatusNotice((prev) => ({
        id: (prev?.id ?? 0) + 1,
        kind: 'error',
        text: ui.sourceArchiveFailed.replace(
          '{err}',
          err instanceof Error ? err.message : String(err),
        ),
      }));
    } finally {
      setDownloading(false);
    }
  };

  return (
    <div className="min-h-screen flex flex-col bg-neutral-100 text-black dark:bg-neutral-950 dark:text-white transition-colors">
      <header className="bg-white dark:bg-black border-b border-black dark:border-white">
        <div className="max-w-[1440px] mx-auto px-4 sm:px-6 py-2.5 min-h-16 flex flex-wrap items-center justify-between gap-x-6 gap-y-2">
          <a
            href="#top"
            onClick={(e) => {
              e.preventDefault();
              setActiveTab('preview');
            }}
            className="inline-flex items-center gap-2.5 whitespace-nowrap shrink-0 ui-focus"
          >
            <img
              src="/icon.png"
              alt="Nufolio"
              referrerPolicy="no-referrer"
              className="w-7 h-7 object-contain bg-white border border-black/15 dark:border-white/30"
            />
            <span className="text-lg font-bold tracking-tight font-eink">Nufolio</span>
          </a>

          <nav
            aria-label={ui.primaryNavAria}
            className="order-3 md:order-2 w-full md:w-auto flex items-center flex-wrap gap-x-5 gap-y-1 text-sm font-eink"
          >
            <button
              type="button"
              onClick={() => setActiveTab('preview')}
              aria-current={activeTab === 'preview' ? 'page' : undefined}
              className={`inline-flex items-center gap-1.5 min-h-[38px] border-b-2 transition-colors cursor-pointer whitespace-nowrap shrink-0 ui-focus ${
                activeTab === 'preview'
                  ? 'border-black dark:border-white font-bold text-black dark:text-white'
                  : 'border-transparent text-neutral-600 dark:text-neutral-300 hover:text-black dark:hover:text-white'
              }`}
            >
              <Palette className="w-4 h-4 shrink-0" aria-hidden="true" />
              <span>{ui.tabEditor}</span>
            </button>
            <button
              type="button"
              onClick={() => {
                setSourceVisited(true);
                setActiveTab('source');
              }}
              aria-current={activeTab === 'source' ? 'page' : undefined}
              className={`inline-flex items-center gap-1.5 min-h-[38px] border-b-2 transition-colors cursor-pointer whitespace-nowrap shrink-0 ui-focus ${
                activeTab === 'source'
                  ? 'border-black dark:border-white font-bold text-black dark:text-white'
                  : 'border-transparent text-neutral-600 dark:text-neutral-300 hover:text-black dark:hover:text-white'
              }`}
            >
              <Code2 className="w-4 h-4 shrink-0" aria-hidden="true" />
              <span>{ui.tabRustSource}</span>
            </button>
            <button
              type="button"
              aria-haspopup="dialog"
              onClick={() => setShowSettings(true)}
              className="inline-flex items-center min-h-[38px] border-b-2 border-transparent text-neutral-600 dark:text-neutral-300 hover:text-black dark:hover:text-white transition-colors cursor-pointer whitespace-nowrap shrink-0 ui-focus"
            >
              {tr.btn_settings}
            </button>
            <button
              type="button"
              aria-haspopup="dialog"
              onClick={() => setShowAbout(true)}
              className="inline-flex items-center min-h-[38px] border-b-2 border-transparent text-neutral-600 dark:text-neutral-300 hover:text-black dark:hover:text-white transition-colors cursor-pointer whitespace-nowrap shrink-0 ui-focus"
            >
              {tr.btn_about}
            </button>
          </nav>

          <button
            type="button"
            onClick={handleDownloadSource}
            disabled={downloading}
            className="order-2 md:order-3 inline-flex items-center gap-2 px-3.5 sm:px-4 py-2 min-h-[38px] text-xs sm:text-sm font-bold font-eink text-white bg-black border border-black hover:bg-neutral-800 dark:text-black dark:bg-white dark:border-white dark:hover:bg-neutral-200 disabled:opacity-60 rounded-none cursor-pointer whitespace-nowrap shrink-0 ui-press ui-focus"
          >
            {downloaded ? (
              <Check className="w-4 h-4 ui-pop" aria-hidden="true" />
            ) : (
              <Download className="w-4 h-4" aria-hidden="true" />
            )}
            <span>
              {downloading ? ui.packaging : downloaded ? ui.archiveReady : ui.downloadSource}
            </span>
          </button>
        </div>
      </header>

      <main className="flex-1 max-w-[1440px] w-full mx-auto px-4 sm:px-6 py-6">
        {activeTab === 'source' && statusNotice && (
          <div
            role={statusNotice.kind === 'error' ? 'alert' : 'status'}
            aria-live={statusNotice.kind === 'error' ? 'assertive' : 'polite'}
            className={`mb-4 px-4 py-2.5 border text-xs font-mono ${
              statusNotice.kind === 'error'
                ? 'border-red-700 text-red-700 bg-white dark:border-red-400 dark:text-red-400 dark:bg-black'
                : 'border-black text-black bg-white dark:border-white dark:text-white dark:bg-black'
            }`}
          >
            {statusNotice.text}
          </div>
        )}
        <div className={activeTab === 'preview' ? 'ui-panel-in' : 'hidden'}>
          <EInkEditorPreview
            prefs={prefs}
            onPrefsChange={updatePrefs}
            externalNotice={statusNotice}
            globalModalOpen={showSettings || showAbout}
          />
        </div>
        {sourceVisited && (
          <div className={activeTab === 'source' ? 'ui-panel-in' : 'hidden'}>
            <SourceExplorerView isDark={isDark} lang={prefs.language} />
          </div>
        )}
      </main>

      <footer className="max-w-[1440px] w-full mx-auto px-4 sm:px-6 pb-6 pt-2 flex flex-wrap items-center justify-between gap-4 text-xs text-neutral-600 dark:text-neutral-400 font-eink">
        <span>Nufolio v{__APP_VERSION__} · MIT License</span>
        <span>
          Made with <span className="text-red-600 dark:text-red-400" aria-label={ui.loveAria}>&#x2764;&#xFE0E;</span> by{' '}
          RustedNewfie
        </span>
      </footer>

      <SettingsModal
        open={showSettings}
        prefs={prefs}
        onChange={setPrefs}
        onSaveDefault={(next) => {
          savePrefs(next);
          setStatusNotice((prev) => ({
            id: (prev?.id ?? 0) + 1,
            kind: 'success',
            text: getTranslations(next.language).msg_saved_defaults,
          }));
        }}
        onResetDefaults={(next) => {
          savePrefs(next);
          setStatusNotice((prev) => ({
            id: (prev?.id ?? 0) + 1,
            kind: 'success',
            text: getPreviewUiText(next.language).defaultsReset,
          }));
        }}
        onClose={() => setShowSettings(false)}
      />

      <AboutModal
        open={showAbout}
        onClose={() => setShowAbout(false)}
        isDark={isDark}
        lang={prefs.language}
      />
    </div>
  );
}
