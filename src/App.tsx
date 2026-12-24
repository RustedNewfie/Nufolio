import { useState } from 'react';
import { Code2, Download, Palette } from 'lucide-react';
import { AboutModal } from './preview/AboutModal';
import { EInkEditorPreview } from './preview/EInkEditorPreview';
import { SourceExplorerView } from './preview/SourceExplorerView';
import { downloadRustSourceArchive } from './preview/rustFiles';

export default function App() {
  const [activeTab, setActiveTab] = useState<'preview' | 'source'>('preview');
  const [showAbout, setShowAbout] = useState(false);
  const [downloading, setDownloading] = useState(false);

  const handleDownloadSource = async () => {
    setDownloading(true);
    try {
      await downloadRustSourceArchive();
    } finally {
      setDownloading(false);
    }
  };

  return (
    <div className="min-h-screen bg-[#f4f4f4] text-black flex flex-col">
      <header className="bg-white border-b border-black">
        <div className="max-w-[1440px] mx-auto px-6 h-16 flex items-center justify-between gap-8">
          <div className="flex items-center gap-2.5 whitespace-nowrap shrink-0">
            <img
              src="/icon.png"
              alt="Nufolio"
              referrerPolicy="no-referrer"
              className="w-7 h-7 object-contain"
            />
            <span className="text-base font-bold tracking-tight font-eink">
              Nufolio
            </span>
          </div>

          <nav className="flex items-center gap-6 text-xs font-eink">
            <button
              type="button"
              onClick={() => setActiveTab('preview')}
              className={`inline-flex items-center gap-1.5 pb-0.5 transition-colors cursor-pointer whitespace-nowrap shrink-0 border-b ${
                activeTab === 'preview'
                  ? 'border-black font-bold text-black'
                  : 'border-transparent text-neutral-600 hover:text-black'
              }`}
            >
              <Palette className="w-3.5 h-3.5" />
              <span>E-Ink GUI</span>
            </button>
            <button
              type="button"
              onClick={() => setActiveTab('source')}
              className={`inline-flex items-center gap-1.5 pb-0.5 transition-colors cursor-pointer whitespace-nowrap shrink-0 border-b ${
                activeTab === 'source'
                  ? 'border-black font-bold text-black'
                  : 'border-transparent text-neutral-600 hover:text-black'
              }`}
            >
              <Code2 className="w-3.5 h-3.5" />
              <span>Rust Source</span>
            </button>
            <button
              type="button"
              onClick={() => setShowAbout(true)}
              className="pb-0.5 border-b border-transparent text-neutral-600 hover:text-black transition-colors cursor-pointer whitespace-nowrap shrink-0"
            >
              About
            </button>
          </nav>

          <button
            type="button"
            onClick={handleDownloadSource}
            disabled={downloading}
            className="inline-flex items-center gap-2 px-4 py-2 text-xs font-bold font-eink text-white bg-black border border-black rounded-none hover:bg-neutral-800 disabled:opacity-60 transition-colors cursor-pointer whitespace-nowrap shrink-0"
          >
            <Download className="w-3.5 h-3.5" />
            <span>{downloading ? 'Packaging…' : 'Download Rust Source'}</span>
          </button>
        </div>
      </header>

      <main className="flex-1 max-w-[1440px] w-full mx-auto px-6 py-6">
        {activeTab === 'preview' ? <EInkEditorPreview /> : <SourceExplorerView />}
      </main>

      <footer className="max-w-[1440px] w-full mx-auto px-6 pb-6 pt-2 flex flex-wrap items-center justify-between gap-2 text-[11px] text-neutral-600 font-eink">
        <span>
          Nufolio v0.0.7 · Native Rust (eframe/egui) web preview · MIT License
        </span>
        <span>
          Made with <span style={{ color: '#DC2626' }}>&#x2764;&#xFE0E;</span> by RustedNewfie
        </span>
      </footer>

      <AboutModal open={showAbout} onClose={() => setShowAbout(false)} />
    </div>
  );
}
