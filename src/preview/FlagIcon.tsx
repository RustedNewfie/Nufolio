import type { LangCode } from './i18n';

/** Crisp 18x12 SVG mini-flags mirroring Nuflow's src/app/flags.rs painter. */
export function FlagIcon({ code }: { code: LangCode }) {
  const c = '#F8FAFC';
  const bk = '#18181B';
  const r = '#D62828';
  const b = '#1D4ED8';
  const db = '#113882';
  const lb = '#3892E3';
  const y = '#FACC15';
  const g = '#15803D';
  const o = '#EA580C';
  const m = '#8C1E3C';

  const h = (top: number, bot: number, fill: string) => (
    <rect x={0} y={top * 12} width={18} height={(bot - top) * 12} fill={fill} />
  );
  const v = (left: number, right: number, fill: string) => (
    <rect x={left * 18} y={0} width={(right - left) * 18} height={12} fill={fill} />
  );

  let body: React.ReactNode;
  switch (code) {
    case 'en':
      body = (
        <>
          <rect width="18" height="12" fill={db} />
          <line x1="0" y1="0" x2="18" y2="12" stroke={c} strokeWidth="2.2" />
          <line x1="0" y1="12" x2="18" y2="0" stroke={c} strokeWidth="2.2" />
          <line x1="0" y1="0" x2="18" y2="12" stroke={r} strokeWidth="1" />
          <line x1="0" y1="12" x2="18" y2="0" stroke={r} strokeWidth="1" />
          {h(0.36, 0.64, c)}{v(0.4, 0.6, c)}{h(0.42, 0.58, r)}{v(0.44, 0.56, r)}
        </>
      );
      break;
    case 'es': body = <>{h(0, 0.25, r)}{h(0.25, 0.75, y)}{h(0.75, 1, r)}</>; break;
    case 'fr': body = <>{v(0, 0.34, b)}{v(0.33, 0.67, c)}{v(0.66, 1, r)}</>; break;
    case 'pt': body = <>{v(0, 0.4, g)}{v(0.4, 1, r)}<circle cx="7.2" cy="6" r="2.2" fill={y} /></>; break;
    case 'de': body = <>{h(0, 0.34, bk)}{h(0.33, 0.67, r)}{h(0.66, 1, y)}</>; break;
    case 'tr': body = <><rect width="18" height="12" fill={r} /><circle cx="7.2" cy="6" r="3" fill={c} /><circle cx="8.2" cy="6" r="2.3" fill={r} /><circle cx="12.2" cy="6" r="1.1" fill={c} /></>; break;
    case 'pl': body = <>{h(0, 0.5, c)}{h(0.5, 1, r)}</>; break;
    case 'cs': body = <>{h(0, 0.5, c)}{h(0.5, 1, r)}<polygon points="0,0 9,6 0,12" fill={db} /></>; break;
    case 'sv': body = <><rect width="18" height="12" fill={b} />{h(0.4, 0.6, y)}{v(0.28, 0.41, y)}</>; break;
    case 'fi': body = <><rect width="18" height="12" fill={c} />{h(0.38, 0.62, b)}{v(0.28, 0.43, b)}</>; break;
    case 'nb': body = <><rect width="18" height="12" fill={r} />{h(0.35, 0.65, c)}{v(0.26, 0.44, c)}{h(0.42, 0.58, db)}{v(0.3, 0.4, db)}</>; break;
    case 'da': body = <><rect width="18" height="12" fill={r} />{h(0.41, 0.59, c)}{v(0.28, 0.4, c)}</>; break;
    case 'sk': body = <>{h(0, 0.34, c)}{h(0.33, 0.67, b)}{h(0.66, 1, r)}<rect x="3.5" y="3.5" width="4" height="5" rx="0.8" fill={r} /></>; break;
    case 'sl': body = <>{h(0, 0.34, c)}{h(0.33, 0.67, b)}{h(0.66, 1, r)}<rect x="3.5" y="2.2" width="3.2" height="3.2" rx="0.6" fill={db} /></>; break;
    case 'hr': body = <>{h(0, 0.34, r)}{h(0.33, 0.67, c)}{h(0.66, 1, db)}<rect x="7" y="3.5" width="4" height="4.5" fill={r} /></>; break;
    case 'it': body = <>{v(0, 0.34, g)}{v(0.33, 0.67, c)}{v(0.66, 1, r)}</>; break;
    case 'nl': body = <>{h(0, 0.34, r)}{h(0.33, 0.67, c)}{h(0.66, 1, db)}</>; break;
    case 'hu': body = <>{h(0, 0.34, r)}{h(0.33, 0.67, c)}{h(0.66, 1, g)}</>; break;
    case 'ro': body = <>{v(0, 0.34, db)}{v(0.33, 0.67, y)}{v(0.66, 1, r)}</>; break;
    case 'lt': body = <>{h(0, 0.34, y)}{h(0.33, 0.67, g)}{h(0.66, 1, r)}</>; break;
    case 'lv': body = <>{h(0, 0.4, m)}{h(0.4, 0.6, c)}{h(0.6, 1, m)}</>; break;
    case 'et': body = <>{h(0, 0.34, lb)}{h(0.33, 0.67, bk)}{h(0.66, 1, c)}</>; break;
    case 'is': body = <><rect width="18" height="12" fill={db} />{h(0.35, 0.65, c)}{v(0.26, 0.44, c)}{h(0.42, 0.58, r)}{v(0.3, 0.4, r)}</>; break;
    case 'ca': body = <>{h(0, 1, y)}{h(0.11, 0.22, r)}{h(0.33, 0.44, r)}{h(0.55, 0.66, r)}{h(0.77, 0.88, r)}</>; break;
    case 'eu': body = <><rect width="18" height="12" fill={r} /><line x1="0" y1="0" x2="18" y2="12" stroke={g} strokeWidth="2.4" /><line x1="0" y1="12" x2="18" y2="0" stroke={g} strokeWidth="2.4" />{h(0.4, 0.6, c)}{v(0.42, 0.58, c)}</>; break;
    case 'gl': body = <><rect width="18" height="12" fill={c} /><line x1="0" y1="0" x2="18" y2="12" stroke={lb} strokeWidth="2.8" /></>; break;
    case 'cy': body = <>{h(0, 0.5, c)}{h(0.5, 1, g)}<circle cx="9" cy="6" r="2.6" fill={r} /></>; break;
    case 'ga': body = <>{v(0, 0.34, g)}{v(0.33, 0.67, c)}{v(0.66, 1, o)}</>; break;
    case 'mt': body = <>{v(0, 0.5, c)}{v(0.5, 1, r)}<rect x="2" y="1.5" width="3" height="3" fill="#9CA3AF" /></>; break;
    case 'sq': body = <><rect width="18" height="12" fill={r} /><polygon points="9,2.8 11.8,6 9,9.2 6.2,6" fill={bk} /></>; break;
    case 'vi': body = <><rect width="18" height="12" fill={r} /><polygon points="9,2.5 10,5.2 12.8,5.2 10.5,6.9 11.4,9.5 9,7.9 6.6,9.5 7.5,6.9 5.2,5.2 8,5.2" fill={y} /></>; break;
    case 'id': body = <>{h(0, 0.5, r)}{h(0.5, 1, c)}</>; break;
    case 'ms': body = <>{h(0, 1, r)}{h(0.14, 0.28, c)}{h(0.42, 0.56, c)}{h(0.7, 0.84, c)}<rect width="8.5" height="6.2" fill={db} /><circle cx="3.8" cy="3.1" r="1.8" fill={y} /></>; break;
    case 'fil': body = <>{h(0, 0.5, b)}{h(0.5, 1, r)}<polygon points="0,0 8.5,6 0,12" fill={c} /><circle cx="3" cy="6" r="1.4" fill={y} /></>; break;
    case 'sw': body = <><rect width="18" height="12" fill={lb} /><polygon points="0,0 13,0 0,9" fill={g} /><polygon points="18,12 5,12 18,3" fill={b} /><line x1="0" y1="12" x2="18" y2="0" stroke={y} strokeWidth="4" /><line x1="0" y1="12" x2="18" y2="0" stroke={bk} strokeWidth="2.4" /></>; break;
    case 'uk': body = <>{h(0, 0.5, b)}{h(0.5, 1, y)}</>; break;
    case 'bg': body = <>{h(0, 0.34, c)}{h(0.33, 0.67, g)}{h(0.66, 1, r)}</>; break;
    case 'sr': body = <>{h(0, 0.34, r)}{h(0.33, 0.67, db)}{h(0.66, 1, c)}</>; break;
    case 'ru': body = <>{h(0, 0.34, c)}{h(0.33, 0.67, b)}{h(0.66, 1, r)}</>; break;
    case 'be': body = <>{h(0, 0.66, r)}{h(0.66, 1, g)}{v(0, 0.16, c)}</>; break;
    case 'mk': body = <><rect width="18" height="12" fill={r} /><line x1="0" y1="0" x2="18" y2="12" stroke={y} strokeWidth="1.5" /><line x1="0" y1="12" x2="18" y2="0" stroke={y} strokeWidth="1.5" /><line x1="9" y1="0" x2="9" y2="12" stroke={y} strokeWidth="1.3" /><line x1="0" y1="6" x2="18" y2="6" stroke={y} strokeWidth="1.3" /><circle cx="9" cy="6" r="2.2" fill={y} /></>; break;
    case 'el': body = <>{h(0, 1, b)}{h(0.22, 0.44, c)}{h(0.66, 0.88, c)}<rect width="7" height="6.5" fill={b} />{<rect x="2.6" y="0" width="1.8" height="6.5" fill={c} />}{<rect x="0" y="2.4" width="7" height="1.8" fill={c} />}</>; break;
    case 'hy': body = <>{h(0, 0.34, r)}{h(0.33, 0.67, db)}{h(0.66, 1, o)}</>; break;
    case 'ka': body = <><rect width="18" height="12" fill={c} />{h(0.41, 0.59, r)}{v(0.43, 0.57, r)}<rect x="3" y="1.5" width="1.2" height="2.4" fill={r} /><rect x="13.8" y="1.5" width="1.2" height="2.4" fill={r} /><rect x="3" y="8.1" width="1.2" height="2.4" fill={r} /><rect x="13.8" y="8.1" width="1.2" height="2.4" fill={r} /></>; break;
  }

  return (
    <svg
      width="18"
      height="12"
      viewBox="0 0 18 12"
      className="shrink-0 border border-black/25 dark:border-white/25"
      aria-hidden="true"
    >
      {body}
    </svg>
  );
}
