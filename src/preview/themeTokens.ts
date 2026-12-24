export interface EInkTokens {
  isDark: boolean;
  frameClass: string;
  panelBorder: string;
  dividerClass: string;
  subtleSurface: string;
  mutedClass: string;
  inputClass: string;
  secondaryBtn: string;
  primaryBtn: string;
  ghostBtn: string;
}

/** Shared monochrome E-Ink Tailwind tokens matching Nufolio's src/app/theme.rs. */
export function getEInkTokens(isDark: boolean): EInkTokens {
  return {
    isDark,
    frameClass: isDark
      ? 'bg-black text-white border-white'
      : 'bg-white text-black border-black',
    panelBorder: isDark ? 'border-white' : 'border-black',
    dividerClass: isDark ? 'border-white/20' : 'border-black/15',
    subtleSurface: isDark ? 'bg-neutral-950' : 'bg-neutral-50',
    mutedClass: isDark ? 'text-neutral-300' : 'text-neutral-600',
    inputClass: isDark
      ? 'bg-black text-white border-white/60 focus:border-white placeholder:text-neutral-500 ui-focus'
      : 'bg-white text-black border-black/45 focus:border-black placeholder:text-neutral-400 ui-focus',
    secondaryBtn: isDark
      ? 'bg-black text-white border-white/80 hover:bg-neutral-900 hover:border-white disabled:text-neutral-500 disabled:border-neutral-800 ui-press ui-focus'
      : 'bg-white text-black border-black/80 hover:bg-neutral-100 hover:border-black disabled:text-neutral-400 disabled:border-neutral-300 ui-press ui-focus',
    primaryBtn: isDark
      ? 'bg-white text-black border-white hover:bg-neutral-200 disabled:bg-neutral-900 disabled:text-neutral-500 disabled:border-neutral-800 ui-press ui-focus'
      : 'bg-black text-white border-black hover:bg-neutral-800 disabled:bg-neutral-200 disabled:text-neutral-500 disabled:border-neutral-300 ui-press ui-focus',
    ghostBtn: isDark
      ? 'text-neutral-300 hover:text-white disabled:text-neutral-600 ui-press ui-focus'
      : 'text-neutral-600 hover:text-black disabled:text-neutral-400 ui-press ui-focus',
  };
}
