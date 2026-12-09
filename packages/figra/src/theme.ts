import type { ThemeMode } from './types.js';

function normalizeThemeToken(raw: string | null | undefined): ThemeMode | null {
  if (!raw) return null;
  const val = raw.trim().toLowerCase();
  if (val === 'dark') return 'dark';
  if (val === 'light') return 'light';
  return null;
}

function readElementTheme(el: Element): ThemeMode | null {
  const dataTheme =
    normalizeThemeToken(el.getAttribute('data-theme')) ??
    normalizeThemeToken(el.getAttribute('data-color-mode'));
  if (dataTheme) return dataTheme;

  if (el.classList.contains('dark') || el.classList.contains('theme-dark')) {
    return 'dark';
  }
  if (el.classList.contains('light') || el.classList.contains('theme-light')) {
    return 'light';
  }
  return null;
}

export function resolveHostTheme(el?: Element | null): ThemeMode {
  if (typeof document === 'undefined') {
    return 'light';
  }

  let cursor: Element | null = el ?? null;
  while (cursor) {
    const resolved = readElementTheme(cursor);
    if (resolved) return resolved;
    cursor = cursor.parentElement;
  }

  if (document.body) {
    const bodyTheme = readElementTheme(document.body);
    if (bodyTheme) return bodyTheme;
  }

  const rootTheme = readElementTheme(document.documentElement);
  if (rootTheme) return rootTheme;

  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  }
  return 'light';
}

export function observeHostTheme(
  el: Element | null,
  onChange: (resolved: ThemeMode) => void,
): () => void {
  if (typeof window === 'undefined' || typeof document === 'undefined') {
    return () => {};
  }

  let current = resolveHostTheme(el);
  const emitIfChanged = (): void => {
    const next = resolveHostTheme(el);
    if (next !== current) {
      current = next;
      onChange(next);
    }
  };

  const mql =
    typeof window.matchMedia === 'function'
      ? window.matchMedia('(prefers-color-scheme: dark)')
      : null;
  const onMediaChange = (): void => emitIfChanged();
  mql?.addEventListener('change', onMediaChange);

  const observer =
    typeof MutationObserver === 'function'
      ? new MutationObserver(() => emitIfChanged())
      : null;
  if (observer) {
    const opts: MutationObserverInit = {
      attributes: true,
      attributeFilter: ['class', 'data-theme', 'data-color-mode', 'style'],
    };
    const targets = new Set<Element>([document.documentElement]);
    if (document.body) {
      targets.add(document.body);
    }
    let cursor: Element | null = el;
    while (cursor) {
      targets.add(cursor);
      cursor = cursor.parentElement;
    }
    for (const target of targets) {
      observer.observe(target, opts);
    }
  }

  let disposed = false;
  return () => {
    if (disposed) return;
    disposed = true;
    mql?.removeEventListener('change', onMediaChange);
    observer?.disconnect();
  };
}
