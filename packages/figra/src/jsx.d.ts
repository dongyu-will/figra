import type {
  DisplayList,
  ExportPngOptions,
  ExportSvgOptions,
  LabelVisibility,
  ParamDef,
  SceneJson,
  ThemePreference,
} from './types.js';

export interface FigraDiagramAttributes {
  theme?: ThemePreference;
  width?: number | string;
  height?: number | string;
  interactive?: boolean;
  responsive?: boolean;
  lightbox?: boolean;
  'scroll-guard'?: boolean;
  transparent?: boolean;
  labels?: LabelVisibility;
  'wasm-url'?: string;
  dsl?: string;
  scene?: SceneJson | string;
}

declare global {
  interface HTMLElementTagNameMap {
    'figra-diagram': HTMLElement & {
      scene: SceneJson | string | null;
      dsl: string | null;
      theme: ThemePreference;
      width: number | null;
      height: number | null;
      interactive: boolean;
      responsive: boolean;
      lightbox: boolean;
      scrollGuard: boolean;
      transparent: boolean;
      labels: LabelVisibility;
      wasmUrl: string;
      setParam(id: string, value: number): DisplayList | null;
      resetViewport(): DisplayList | null;
      getParamDefs(): ParamDef[];
      openLightbox(): void;
      exportSvg(options?: ExportSvgOptions): string | null;
      exportPng(options?: ExportPngOptions): Promise<Blob | null>;
      downloadSvg(filename?: string, options?: ExportSvgOptions): void;
      downloadPng(filename?: string, options?: ExportPngOptions): Promise<void>;
    };
  }
}
