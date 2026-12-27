import { type RefObject, useEffect, useRef } from 'react';

const FOCUSABLE_SELECTOR = [
  'a[href]',
  'button:not([disabled])',
  'input:not([disabled]):not([type="hidden"])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  '[tabindex]:not([tabindex="-1"])',
].join(',');

/** Module-level modal stack so only the topmost dialog handles Escape/Tab (UX-17). */
const activeModalStack: symbol[] = [];
let bodyLockCount = 0;
let savedBodyOverflow = '';

export function pushModalToken(token: symbol): void {
  if (!activeModalStack.includes(token)) {
    activeModalStack.push(token);
  }
}

export function removeModalToken(token: symbol): void {
  const idx = activeModalStack.indexOf(token);
  if (idx >= 0) activeModalStack.splice(idx, 1);
}

export function isTopModalToken(token: symbol): boolean {
  return activeModalStack.length > 0 && activeModalStack[activeModalStack.length - 1] === token;
}

export function getActiveModalDepth(): number {
  return activeModalStack.length;
}

function isElementVisible(el: HTMLElement): boolean {
  if (el.getClientRects().length > 0) return true;
  if (typeof window !== 'undefined' && typeof window.getComputedStyle === 'function') {
    const style = window.getComputedStyle(el);
    return style.display !== 'none' && style.visibility !== 'hidden';
  }
  return el.offsetParent !== null;
}

/**
 * Traps keyboard focus inside the topmost open modal dialog, locks background
 * scroll, handles Escape without cascading to lower modals, and restores focus
 * to the trigger element when closed (REV-11, UX-17).
 */
export function useModalFocusTrap(
  active: boolean,
  containerRef: RefObject<HTMLElement | null>,
  onEscape: () => void,
): void {
  const onEscapeRef = useRef(onEscape);
  useEffect(() => {
    onEscapeRef.current = onEscape;
  }, [onEscape]);

  useEffect(() => {
    if (!active) return;

    const token = Symbol('nufolio-modal');
    pushModalToken(token);

    if (typeof document !== 'undefined') {
      if (bodyLockCount === 0) {
        savedBodyOverflow = document.body.style.overflow;
        document.body.style.overflow = 'hidden';
      }
      bodyLockCount += 1;
    }

    const previouslyFocused =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;

    const container = containerRef.current;
    if (container && !container.contains(document.activeElement)) {
      const autoFocusEl = container.querySelector<HTMLElement>('[data-autofocus]');
      const firstFocusable = container.querySelector<HTMLElement>(FOCUSABLE_SELECTOR);
      (autoFocusEl ?? firstFocusable ?? container).focus();
    }

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.defaultPrevented || !isTopModalToken(token)) return;
      if (e.key === 'Escape') {
        e.preventDefault();
        onEscapeRef.current();
        return;
      }
      if (e.key !== 'Tab' || !containerRef.current) return;
      const focusables = Array.from(
        containerRef.current.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR),
      ).filter((el) => isElementVisible(el) || el === document.activeElement);
      if (focusables.length === 0) {
        e.preventDefault();
        return;
      }
      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      const activeEl = document.activeElement as HTMLElement | null;

      if (e.shiftKey) {
        if (!activeEl || !containerRef.current.contains(activeEl) || activeEl === first) {
          e.preventDefault();
          last.focus();
        }
      } else if (!activeEl || !containerRef.current.contains(activeEl) || activeEl === last) {
        e.preventDefault();
        first.focus();
      }
    };

    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      removeModalToken(token);
      if (typeof document !== 'undefined') {
        bodyLockCount = Math.max(0, bodyLockCount - 1);
        if (bodyLockCount === 0) {
          document.body.style.overflow = savedBodyOverflow;
        }
      }
      if (previouslyFocused && document.contains(previouslyFocused)) {
        previouslyFocused.focus();
      }
    };
  }, [active, containerRef]);
}
