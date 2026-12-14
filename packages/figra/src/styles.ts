const FIGRA_BASE_STYLE_CSS = `
.figra-view {
  position: relative;
  display: inline-block;
  overflow: hidden;
  user-select: none;
  -webkit-user-select: none;
  --figra-halo-rgb: 255, 255, 255;
  --figra-halo: rgba(var(--figra-halo-rgb), 0.92);
}

.figra-view[data-figra-theme="dark"] {
  --figra-halo-rgb: 24, 24, 27;
}

.figra-view[data-figra-transparent="true"] {
  --figra-halo: rgba(var(--figra-halo-rgb), 0.78);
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
  text-shadow:
    0 0 3px var(--figra-halo),
    0 0 3px var(--figra-halo),
    1px 0 1px var(--figra-halo),
    -1px 0 1px var(--figra-halo),
    0 1px 1px var(--figra-halo),
    0 -1px 1px var(--figra-halo);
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

.figra-expand-btn {
  position: absolute;
  right: 8px;
  bottom: 8px;
  z-index: 3;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  padding: 0;
  border-radius: 6px;
  border: 1px solid rgba(0, 0, 0, 0.14);
  background: rgba(255, 255, 255, 0.82);
  color: #334155;
  font: 500 14px/1 system-ui, -apple-system, sans-serif;
  cursor: pointer;
  opacity: 0;
  transition: opacity 120ms ease, background-color 120ms ease, border-color 120ms ease;
}

.figra-view:hover .figra-expand-btn,
.figra-view:focus-within .figra-expand-btn,
.figra-expand-btn:focus-visible {
  opacity: 1;
}

@media (hover: none) {
  .figra-expand-btn {
    opacity: 0.88;
  }
}

.figra-view[data-figra-theme="dark"] .figra-expand-btn {
  background: rgba(39, 39, 42, 0.82);
  border-color: rgba(255, 255, 255, 0.16);
  color: #f1f5f9;
}

.figra-expand-btn:hover {
  border-color: #2563eb;
}

dialog.figra-lightbox {
  border: 1px solid #cbd5e1;
  border-radius: 12px;
  padding: 0;
  margin: auto;
  max-width: min(94vw, 980px);
  max-height: 92vh;
  background: #ffffff;
  color: #0f172a;
  box-shadow: 0 24px 60px rgba(15, 23, 42, 0.28);
}

dialog.figra-lightbox[data-figra-theme="dark"] {
  background: #18181b;
  border-color: rgba(255, 255, 255, 0.14);
  color: #f1f5f9;
  color-scheme: dark;
}

dialog.figra-lightbox[open] {
  display: flex;
  flex-direction: column;
}

dialog.figra-lightbox:modal {
  overscroll-behavior: contain;
}

dialog.figra-lightbox::backdrop {
  overflow: hidden;
  overscroll-behavior: contain;
  background: rgba(15, 23, 42, 0.62);
  backdrop-filter: blur(3px);
}

.figra-lightbox-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 14px;
  border-bottom: 1px solid rgba(148, 163, 184, 0.25);
}

.figra-lightbox-title {
  margin: 0;
  font: 600 14px/1.3 system-ui, -apple-system, sans-serif;
}

.figra-lightbox-controls {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}

.figra-lightbox-btn {
  appearance: none;
  border: 1px solid rgba(148, 163, 184, 0.45);
  border-radius: 6px;
  background: transparent;
  color: inherit;
  padding: 4px 10px;
  font: 500 12px/1.3 system-ui, -apple-system, sans-serif;
  cursor: pointer;
}

.figra-lightbox-btn:hover {
  border-color: #2563eb;
}

.figra-lightbox-close {
  font-size: 16px;
  line-height: 1;
  padding: 4px 8px;
}

.figra-lightbox-stage {
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 12px;
  overflow: auto;
}

.figra-lightbox-sliders {
  display: flex;
  flex-wrap: wrap;
  gap: 12px;
  padding: 8px 14px 12px;
  border-top: 1px solid rgba(148, 163, 184, 0.25);
}

.figra-lightbox-slider {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font: 500 12px/1.2 ui-monospace, SFMono-Regular, Menlo, monospace;
}

.figra-lightbox-slider-val {
  min-width: 44px;
  text-align: right;
  opacity: 0.8;
}

.figra-streaming-placeholder {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 10px 14px;
  border: 1px dashed rgba(148, 163, 184, 0.55);
  border-radius: 8px;
  font: 500 12px/1.4 system-ui, -apple-system, sans-serif;
  color: #64748b;
  background: rgba(148, 163, 184, 0.08);
}

.figra-inline-error {
  margin: 0;
  padding: 10px 12px;
  border-radius: 8px;
  border: 1px solid rgba(239, 68, 68, 0.35);
  background: rgba(239, 68, 68, 0.06);
  font: 12px/1.5 ui-monospace, SFMono-Regular, Menlo, monospace;
  overflow-x: auto;
}

.figra-step-bar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 6px;
  padding: 5px 8px;
  border-radius: 8px;
  border: 1px solid rgba(148, 163, 184, 0.28);
  background: rgba(248, 250, 252, 0.9);
  color: #0f172a;
  font: 500 12px/1.3 system-ui, -apple-system, sans-serif;
}

.figra-step-bar[data-figra-theme="dark"] {
  background: rgba(39, 39, 42, 0.88);
  border-color: rgba(255, 255, 255, 0.14);
  color: #f1f5f9;
}

.figra-step-btn {
  appearance: none;
  border: 1px solid rgba(148, 163, 184, 0.42);
  border-radius: 6px;
  background: transparent;
  color: inherit;
  padding: 2px 8px;
  font: 500 12px/1.3 system-ui, -apple-system, sans-serif;
  cursor: pointer;
}

.figra-step-btn:hover:not(:disabled) {
  border-color: #2563eb;
}

.figra-step-btn:disabled {
  opacity: 0.45;
  cursor: default;
}

.figra-step-btn.active {
  background: #2563eb;
  border-color: #2563eb;
  color: #ffffff;
}

.figra-step-caption {
  flex: 1 1 auto;
  min-width: 120px;
  font-size: 12px;
  opacity: 0.88;
}

.figra-storyboard {
  display: grid;
  gap: 14px;
  max-width: 100%;
}

.figra-storyboard-panel {
  display: flex;
  flex-direction: column;
  border-radius: 8px;
  border: 1px solid var(--figra-sb-border);
  background: var(--figra-sb-bg);
  color: var(--figra-sb-text);
  overflow: hidden;
}

.figra-storyboard[data-figra-transparent="true"] .figra-storyboard-panel {
  background: transparent;
}

.figra-storyboard-header {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 10px;
  border-bottom: 1px solid var(--figra-sb-border);
  font: 500 13px/1.3 system-ui, -apple-system, sans-serif;
  min-height: 34px;
  box-sizing: border-box;
}

.figra-storyboard-badge {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 22px;
  height: 20px;
  padding: 0 6px;
  border-radius: 6px;
  background: var(--figra-sb-badge-bg);
  color: var(--figra-sb-badge-fg);
  font: 600 12px/1 system-ui, -apple-system, sans-serif;
  flex: 0 0 auto;
}

.figra-storyboard-title {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.figra-storyboard-stage {
  position: relative;
  overflow: hidden;
}

@media (max-width: 640px) {
  .figra-storyboard {
    grid-template-columns: minmax(0, 1fr) !important;
  }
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
