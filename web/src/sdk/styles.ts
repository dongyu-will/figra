const FIGRA_BASE_STYLE_CSS = `
.figra-view {
  position: relative;
  display: inline-block;
  overflow: hidden;
  user-select: none;
  -webkit-user-select: none;
}

.figra-view:focus-visible {
  outline: 2px solid #2563eb;
  outline-offset: 2px;
}

.figra-labels {
  position: absolute;
  inset: 0;
  pointer-events: none;
  overflow: hidden;
}

.figra-label {
  position: absolute;
  left: 0;
  top: 0;
  line-height: 1;
  white-space: nowrap;
  will-change: transform;
}

.figra-label .katex {
  font-size: 1em;
}

.figra-hud {
  position: absolute;
  right: 8px;
  top: 8px;
  pointer-events: none;
  padding: 3px 8px;
  border-radius: 999px;
  font: 500 11px/1.3 ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  background: rgba(15, 23, 42, 0.82);
  color: #f8fafc;
  backdrop-filter: blur(4px);
  opacity: 0;
  transition: opacity 120ms ease;
  white-space: nowrap;
}

.figra-hud[data-visible="true"] {
  opacity: 1;
}

.figra-label-draggable {
  border-radius: 4px;
  padding: 1px 3px;
  margin: -1px -3px;
  transition: outline-color 0.12s ease, background-color 0.12s ease;
}

.figra-label-draggable:hover {
  outline: 1px dashed var(--accent, #2563eb);
  background: rgba(59, 130, 246, 0.08);
}
`.trim();

export function ensureFigraBaseStyles(): void {
  if (typeof document === 'undefined') return;
  if (document.querySelector('style[data-figra-styles]')) return;
  const styleEl = document.createElement('style');
  styleEl.setAttribute('data-figra-styles', '');
  styleEl.textContent = FIGRA_BASE_STYLE_CSS;
  (document.head ?? document.documentElement).appendChild(styleEl);
}
