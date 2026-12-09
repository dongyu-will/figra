import type { ColorRole, ColorSpec, ThemeMode } from './types.js';

export type PaletteOverrides = Partial<Record<ColorRole, string>>;

const LIGHT_PALETTE: Record<ColorRole, string> = {
  canvas_bg: '#ffffff',
  axis: '#334155',
  grid: '#e2e8f0',
  primary_curve: '#1d4ed8',
  secondary_curve: '#0f766e',
  tertiary_curve: '#7c3aed',
  accent: '#dc2626',
  auxiliary: '#64748b',
  shaded_fill: '#2563eb',
  point_fill: '#1d4ed8',
  point_stroke: '#ffffff',
  label_text: '#0f172a',
};

const DARK_PALETTE: Record<ColorRole, string> = {
  canvas_bg: '#0f172a',
  axis: '#cbd5e1',
  grid: '#1e293b',
  primary_curve: '#60a5fa',
  secondary_curve: '#2dd4bf',
  tertiary_curve: '#a78bfa',
  accent: '#fb7185',
  auxiliary: '#94a3b8',
  shaded_fill: '#3b82f6',
  point_fill: '#60a5fa',
  point_stroke: '#0f172a',
  label_text: '#f1f5f9',
};

export function resolveColor(
  spec: ColorSpec,
  theme: ThemeMode,
  overrides?: PaletteOverrides,
): string {
  const override = overrides?.[spec as ColorRole];
  if (typeof override === 'string' && override.length > 0) {
    return override;
  }
  const palette = theme === 'dark' ? DARK_PALETTE : LIGHT_PALETTE;
  if (spec in palette) {
    return palette[spec as ColorRole];
  }
  return spec;
}
