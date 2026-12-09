import type { DisplayList, ParamDef, SceneJson, ThemeMode } from './types';

export interface FigraDiagramAttributes {
  theme?: ThemeMode;
  width?: number | string;
  height?: number | string;
  interactive?: boolean;
  'wasm-url'?: string;
  scene?: SceneJson | string;
  'prop:scene'?: SceneJson | null;
}

declare global {
  interface HTMLElementTagNameMap {
    'figra-diagram': HTMLElement & {
      scene: SceneJson | string | null;
      theme: ThemeMode;
      width: number | null;
      height: number | null;
      interactive: boolean;
      wasmUrl: string;
      setParam(id: string, value: number): DisplayList | null;
      resetViewport(): DisplayList | null;
      getParamDefs(): ParamDef[];
    };
  }
}
