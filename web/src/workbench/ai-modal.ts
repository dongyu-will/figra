import { saveAiRepairConfig, type AiRepairConfig } from './ai-repair';

export const QUICK_AI_TAGS = [
  '标注遮挡',
  '范围裁切',
  '3D 视角不佳',
  '元素多余',
  '公式有误',
  '更像教材',
];

export function isAiConfigured(cfg: AiRepairConfig): boolean {
  return cfg.apiKey.trim().length > 0 || !cfg.baseUrl.includes('api.openai.com');
}

export interface AiConfigModalHandle {
  backdrop: HTMLDivElement;
  open: () => void;
  isOpen: () => boolean;
}

export function createAiConfigModal(options: {
  getConfig: () => AiRepairConfig;
  setConfig: (cfg: AiRepairConfig) => void;
  onSyncDot: () => void;
  onStatusMessage: (msg: string) => void;
}): AiConfigModalHandle {
  const aiModalBackdrop = document.createElement('div');
  aiModalBackdrop.className = 'review-modal-backdrop';
  const aiModal = document.createElement('div');
  aiModal.className = 'review-modal';

  const aiModalHeader = document.createElement('div');
  aiModalHeader.className = 'review-modal-header';
  const aiModalTitle = document.createElement('h3');
  aiModalTitle.textContent = 'AI 一键返修接口设置（OpenAI 兼容）';
  const aiModalCloseBtn = document.createElement('button');
  aiModalCloseBtn.type = 'button';
  aiModalCloseBtn.className = 'card-btn';
  aiModalCloseBtn.textContent = '关闭';
  aiModalHeader.append(aiModalTitle, aiModalCloseBtn);

  const aiModalTip = document.createElement('p');
  aiModalTip.className = 'card-sub';
  aiModalTip.textContent =
    '配置保存在浏览器本地 localStorage。未配置 Key 时也可直接使用「复制返修 Prompt」或「带意见标重生成」。';

  const aiBaseUrlInput = document.createElement('input');
  aiBaseUrlInput.type = 'text';
  aiBaseUrlInput.className = 'review-note-input';
  aiBaseUrlInput.placeholder =
    'Base URL，如 https://api.openai.com/v1 或 http://localhost:11434/v1';

  const aiModelInput = document.createElement('input');
  aiModelInput.type = 'text';
  aiModelInput.className = 'review-note-input';
  aiModelInput.placeholder = 'Model 名称，如 gpt-4o-mini / qwen2.5-coder';

  const aiKeyInput = document.createElement('input');
  aiKeyInput.type = 'password';
  aiKeyInput.className = 'review-note-input';
  aiKeyInput.placeholder = 'API Key（本地 Ollama 可留空）';

  const aiModalFooter = document.createElement('div');
  aiModalFooter.className = 'review-modal-footer';
  const aiClearKeyBtn = document.createElement('button');
  aiClearKeyBtn.type = 'button';
  aiClearKeyBtn.className = 'card-btn';
  aiClearKeyBtn.textContent = '清空 Key';
  const aiSaveCfgBtn = document.createElement('button');
  aiSaveCfgBtn.type = 'button';
  aiSaveCfgBtn.className = 'review-action-btn approve';
  aiSaveCfgBtn.textContent = '保存设置';
  aiModalFooter.append(aiClearKeyBtn, aiSaveCfgBtn);

  aiModal.append(
    aiModalHeader,
    aiModalTip,
    aiBaseUrlInput,
    aiModelInput,
    aiKeyInput,
    aiModalFooter,
  );
  aiModalBackdrop.appendChild(aiModal);

  const open = (): void => {
    const cfg = options.getConfig();
    aiBaseUrlInput.value = cfg.baseUrl;
    aiModelInput.value = cfg.model;
    aiKeyInput.value = cfg.apiKey;
    aiModalBackdrop.classList.add('open');
  };

  aiModalCloseBtn.addEventListener('click', () => aiModalBackdrop.classList.remove('open'));
  aiModalBackdrop.addEventListener('click', (e) => {
    if (e.target === aiModalBackdrop) aiModalBackdrop.classList.remove('open');
  });
  aiClearKeyBtn.addEventListener('click', () => {
    aiKeyInput.value = '';
    const next = { ...options.getConfig(), apiKey: '' };
    options.setConfig(next);
    saveAiRepairConfig(next);
    options.onSyncDot();
  });
  aiSaveCfgBtn.addEventListener('click', () => {
    const next: AiRepairConfig = {
      baseUrl: aiBaseUrlInput.value.trim() || 'https://api.openai.com/v1',
      model: aiModelInput.value.trim() || 'gpt-4o-mini',
      apiKey: aiKeyInput.value.trim(),
    };
    options.setConfig(next);
    saveAiRepairConfig(next);
    options.onSyncDot();
    aiModalBackdrop.classList.remove('open');
    options.onStatusMessage(`已保存 AI 接口配置（${next.model}）`);
  });

  return {
    backdrop: aiModalBackdrop,
    open,
    isOpen: () => aiModalBackdrop.classList.contains('open'),
  };
}
