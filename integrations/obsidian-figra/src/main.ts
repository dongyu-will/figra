import {
  configureFigraRuntime,
  registerFigraElement,
  type FigraDiagramElement,
  type ThemePreference,
} from 'figra';
import {
  MarkdownRenderChild,
  Plugin,
  PluginSettingTab,
  Setting,
  type App,
} from 'obsidian';

interface FigraPluginSettings {
  theme: ThemePreference;
  lightbox: boolean;
  interactive: boolean;
}

const DEFAULT_SETTINGS: FigraPluginSettings = {
  theme: 'auto',
  lightbox: true,
  interactive: false,
};

class FigraBlockRenderChild extends MarkdownRenderChild {
  private readonly diagram: FigraDiagramElement;
  private readonly onError: (ev: Event) => void;

  constructor(
    containerEl: HTMLElement,
    source: string,
    settings: FigraPluginSettings,
  ) {
    super(containerEl);

    const wrap = document.createElement('div');
    wrap.className = 'figra-obsidian-wrap';
    containerEl.appendChild(wrap);

    this.diagram = document.createElement('figra-diagram') as FigraDiagramElement;
    this.diagram.theme = settings.theme;
    this.diagram.responsive = true;
    this.diagram.lightbox = settings.lightbox;
    this.diagram.scrollGuard = true;
    this.diagram.interactive = settings.interactive;
    this.diagram.dsl = source;

    this.onError = (ev: Event) => {
      const err = (ev as CustomEvent<Error>).detail;
      const pre = document.createElement('pre');
      pre.className = 'figra-obsidian-error';
      pre.textContent = `${source}\n\n/* Figra error: ${err?.message ?? 'failed to render diagram'} */`;
      wrap.replaceChildren(pre);
    };
    this.diagram.addEventListener('figra-error', this.onError);
    wrap.appendChild(this.diagram);
  }

  onunload(): void {
    this.diagram.removeEventListener('figra-error', this.onError);
    this.diagram.remove();
  }
}

export default class FigraObsidianPlugin extends Plugin {
  settings: FigraPluginSettings = { ...DEFAULT_SETTINGS };

  async onload(): Promise<void> {
    await this.loadSettings();

    const pluginDir =
      this.manifest.dir ?? `${this.app.vault.configDir}/plugins/${this.manifest.id}`;
    const wasmPath = `${pluginDir}/figra_wasm_slim.wasm`;
    try {
      const bytes = await this.app.vault.adapter.readBinary(wasmPath);
      configureFigraRuntime({ wasmSource: new Uint8Array(bytes) });
    } catch (err) {
      console.error('[figra] failed to load local figra_wasm_slim.wasm:', err);
    }

    registerFigraElement();
    this.addSettingTab(new FigraSettingTab(this.app, this));

    this.registerMarkdownCodeBlockProcessor('figra', (source, el, ctx) => {
      ctx.addChild(new FigraBlockRenderChild(el, source, this.settings));
    });
  }

  async loadSettings(): Promise<void> {
    const loaded = (await this.loadData()) as Partial<FigraPluginSettings> | null;
    this.settings = { ...DEFAULT_SETTINGS, ...(loaded ?? {}) };
  }

  async saveSettings(): Promise<void> {
    await this.saveData(this.settings);
  }
}

class FigraSettingTab extends PluginSettingTab {
  private readonly plugin: FigraObsidianPlugin;

  constructor(app: App, plugin: FigraObsidianPlugin) {
    super(app, plugin);
    this.plugin = plugin;
  }

  display(): void {
    const { containerEl } = this;
    containerEl.replaceChildren();

    new Setting(containerEl)
      .setName('Diagram theme')
      .setDesc('Auto follows Obsidian light/dark mode (.theme-dark).')
      .addDropdown((dd) => {
        dd.addOption('auto', 'Auto (follow Obsidian)');
        dd.addOption('light', 'Light');
        dd.addOption('dark', 'Dark');
        dd.setValue(this.plugin.settings.theme);
        dd.onChange((val) => {
          this.plugin.settings.theme =
            val === 'dark' ? 'dark' : val === 'light' ? 'light' : 'auto';
          void this.plugin.saveSettings();
        });
      });

    new Setting(containerEl)
      .setName('Lightbox zoom')
      .setDesc('Show an expand button to inspect 2D/3D diagrams in a modal.')
      .addToggle((toggle) => {
        toggle.setValue(this.plugin.settings.lightbox);
        toggle.onChange((val) => {
          this.plugin.settings.lightbox = val;
          void this.plugin.saveSettings();
        });
      });

    new Setting(containerEl)
      .setName('Inline interaction')
      .setDesc('Allow direct drag/pan/orbit inline (scroll-guard stays enabled).')
      .addToggle((toggle) => {
        toggle.setValue(this.plugin.settings.interactive);
        toggle.onChange((val) => {
          this.plugin.settings.interactive = val;
          void this.plugin.saveSettings();
        });
      });
  }
}
