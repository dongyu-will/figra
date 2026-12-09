import type { ReviewRecord, ReviewStatus } from './dsl-writeback';

export interface ReviewDatasetInput {
  key: string;
  label: string;
  rawJsonl: string;
}

export type ReviewFilter = 'all' | 'issues' | ReviewStatus;

export interface PersistedReviewItem {
  dsl: string;
  review_status: ReviewStatus;
  review_note: string;
}

const STORAGE_PREFIX = 'figra_m3_review_v1:';
const CUSTOM_DATASETS_KEY = 'figra_m3_custom_datasets_v1';

export function storageKey(datasetKey: string): string {
  return `${STORAGE_PREFIX}${datasetKey}`;
}

export function hashDatasetText(raw: string): string {
  let h = 2166136261;
  for (let i = 0; i < raw.length; i += 1) {
    h ^= raw.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0).toString(16).padStart(8, '0');
}

export function loadSavedCustomDatasets(): ReviewDatasetInput[] {
  try {
    const raw = window.localStorage.getItem(CUSTOM_DATASETS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (d): d is ReviewDatasetInput =>
        typeof d === 'object' &&
        d !== null &&
        typeof (d as ReviewDatasetInput).key === 'string' &&
        typeof (d as ReviewDatasetInput).label === 'string' &&
        typeof (d as ReviewDatasetInput).rawJsonl === 'string',
    );
  } catch {
    return [];
  }
}

export function saveCustomDatasets(
  allDatasets: ReviewDatasetInput[],
  builtinKeys: Set<string>,
): void {
  try {
    const custom = allDatasets.filter((d) => !builtinKeys.has(d.key));
    if (custom.length === 0) {
      window.localStorage.removeItem(CUSTOM_DATASETS_KEY);
    } else {
      window.localStorage.setItem(CUSTOM_DATASETS_KEY, JSON.stringify(custom));
    }
  } catch {
    // ignore storage quota errors
  }
}

export function loadPersistedMap(datasetKey: string): Record<string, PersistedReviewItem> {
  try {
    const raw = window.localStorage.getItem(storageKey(datasetKey));
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return typeof parsed === 'object' && parsed !== null
      ? (parsed as Record<string, PersistedReviewItem>)
      : {};
  } catch {
    return {};
  }
}

export function savePersistedMap(datasetKey: string, records: ReviewRecord[]): void {
  try {
    const payload: Record<string, PersistedReviewItem> = {};
    for (const r of records) {
      if (r.dsl !== r.originalDsl || r.review_status !== 'pending' || r.review_note.trim()) {
        payload[r.id] = {
          dsl: r.dsl,
          review_status: r.review_status,
          review_note: r.review_note,
        };
      }
    }
    if (Object.keys(payload).length === 0) {
      window.localStorage.removeItem(storageKey(datasetKey));
    } else {
      window.localStorage.setItem(storageKey(datasetKey), JSON.stringify(payload));
    }
  } catch {
    // ignore quota / storage errors
  }
}

export function triggerDownload(filename: string, content: string): void {
  const blob = new Blob([content], { type: 'application/x-ndjson;charset=utf-8' });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}
