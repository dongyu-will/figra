import type { SceneJson } from './types.js';

export interface FigraDslPlugin {
  name: string;
  transformDsl?: (dsl: string) => string;
  transformScene?: (scene: SceneJson) => SceneJson;
}

const registeredPlugins: FigraDslPlugin[] = [];
let pluginRevision = 0;

export function registerFigraPlugin(plugin: FigraDslPlugin): void {
  const idx = registeredPlugins.findIndex((p) => p.name === plugin.name);
  if (idx >= 0) {
    registeredPlugins[idx] = plugin;
  } else {
    registeredPlugins.push(plugin);
  }
  pluginRevision += 1;
}

export function unregisterFigraPlugin(name: string): boolean {
  const idx = registeredPlugins.findIndex((p) => p.name === name);
  if (idx < 0) return false;
  registeredPlugins.splice(idx, 1);
  pluginRevision += 1;
  return true;
}

export function getRegisteredFigraPlugins(): readonly FigraDslPlugin[] {
  return registeredPlugins.slice();
}

export function getFigraPluginRevision(): number {
  return pluginRevision;
}

export function hasFigraScenePlugins(): boolean {
  return registeredPlugins.some((p) => Boolean(p.transformScene));
}

export function applyFigraPluginsToDsl(
  dsl: string,
  plugins: readonly FigraDslPlugin[] = registeredPlugins,
): string {
  let out = dsl;
  for (const plugin of plugins) {
    if (plugin.transformDsl) {
      out = plugin.transformDsl(out);
    }
  }
  return out;
}

export function applyFigraPluginsToScene(
  scene: SceneJson,
  plugins: readonly FigraDslPlugin[] = registeredPlugins,
): SceneJson {
  let out = scene;
  for (const plugin of plugins) {
    if (plugin.transformScene) {
      out = plugin.transformScene(out);
    }
  }
  return out;
}

export function createMacroPlugin(
  name: string,
  macros: Record<string, (args: string, rawLine: string) => string>,
): FigraDslPlugin {
  return {
    name,
    transformDsl(dsl: string): string {
      const lines = dsl.split(/\r?\n/);
      const out: string[] = [];
      for (const rawLine of lines) {
        const trimmed = rawLine.trim();
        if (!trimmed || trimmed.startsWith('#')) {
          out.push(rawLine);
          continue;
        }
        const match = /^([A-Za-z_][A-Za-z0-9_]*)(?:\s+(.*))?$/.exec(trimmed);
        if (match) {
          const kw = match[1];
          if (Object.hasOwn(macros, kw)) {
            const rest = (match[2] ?? '').trim();
            out.push(macros[kw](rest, rawLine));
            continue;
          }
        }
        out.push(rawLine);
      }
      return out.join('\n');
    },
  };
}
