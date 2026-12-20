export interface EInkTokens {
  isDark: boolean;
  frameClass: string;
  panelBorder: string;
  dividerClass: string;
  mutedClass: string;
  inputClass: string;
  secondaryBtn: string;
  primaryBtn: string;
}

/** Shared monochrome E-Ink Tailwind tokens matching Nuflow's src/app/theme.rs. */
export function getEInkTokens(isDark: boolean): EInkTokens {
  return {
    isDark,
    frameClass: isDark
      ? 'bg-black text-white border-white'
      : 'bg-white text-black border-black',
    panelBorder: isDark ? 'border-white' : 'border-black',
    dividerClass: isDark ? 'border-white/25' : 'border-black/20',
    mutedClass: isDark ? 'text-neutral-300' : 'text-neutral-600',
    inputClass: isDark
      ? 'bg-black text-white border-white focus:border-white focus:outline-none'
      : 'bg-white text-black border-black focus:border-black focus:outline-none',
    secondaryBtn: isDark
      ? 'bg-black text-white border-white hover:bg-[#262626] disabled:text-neutral-500 disabled:border-neutral-700'
      : 'bg-white text-black border-black hover:bg-[#e8e8e8] disabled:text-neutral-400 disabled:border-neutral-300',
    primaryBtn: isDark
      ? 'bg-white text-black border-white hover:bg-neutral-200 disabled:bg-neutral-800 disabled:text-neutral-500 disabled:border-neutral-700'
      : 'bg-black text-white border-black hover:bg-neutral-800 disabled:bg-neutral-200 disabled:text-neutral-500 disabled:border-neutral-300',
  };
}
