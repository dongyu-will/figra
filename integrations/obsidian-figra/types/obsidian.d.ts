declare module 'obsidian' {
  export class MarkdownRenderChild {
    containerEl: HTMLElement;
    constructor(containerEl: HTMLElement);
    onload(): void;
    onunload(): void;
  }

  export interface MarkdownPostProcessorContext {
    addChild(child: MarkdownRenderChild): void;
  }

  export interface PluginManifest {
    id: string;
    dir?: string;
    version: string;
  }

  export interface VaultAdapter {
    readBinary(normalizedPath: string): Promise<ArrayBuffer>;
  }

  export interface App {
    vault: {
      adapter: VaultAdapter;
      configDir: string;
    };
  }

  export class Plugin {
    app: App;
    manifest: PluginManifest;
    onload(): Promise<void> | void;
    onunload(): void;
    loadData(): Promise<unknown>;
    saveData(data: unknown): Promise<void>;
    addSettingTab(settingTab: PluginSettingTab): void;
    registerMarkdownCodeBlockProcessor(
      language: string,
      handler: (
        source: string,
        el: HTMLElement,
        ctx: MarkdownPostProcessorContext,
      ) => Promise<void> | void,
    ): void;
  }

  export class PluginSettingTab {
    app: App;
    containerEl: HTMLElement;
    constructor(app: App, plugin: Plugin);
    display(): void;
  }

  export class Setting {
    constructor(containerEl: HTMLElement);
    setName(name: string): this;
    setDesc(desc: string): this;
    addDropdown(
      cb: (dropdown: {
        addOption(value: string, display: string): unknown;
        setValue(value: string): unknown;
        onChange(cb: (value: string) => void): unknown;
      }) => void,
    ): this;
    addToggle(
      cb: (toggle: {
        setValue(value: boolean): unknown;
        onChange(cb: (value: boolean) => void): unknown;
      }) => void,
    ): this;
  }
}
