import type { ThemeMode } from '../sdk/types';

export interface PlaygroundShareState {
  dsl: string;
  theme?: ThemeMode;
  presetId?: string;
}

const HASH_PREFIX = '#playground=';

function bytesToBase64Url(bytes: Uint8Array): string {
  let binary = '';
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/g, '');
}

function base64UrlToBytes(input: string): Uint8Array {
  const padded = input.replace(/-/g, '+').replace(/_/g, '/') + '==='.slice((input.length + 3) % 4);
  const binary = atob(padded);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    out[i] = binary.charCodeAt(i);
  }
  return out;
}

export function encodePlaygroundHash(state: PlaygroundShareState): string {
  const payload: PlaygroundShareState = { dsl: state.dsl };
  if (state.theme === 'light' || state.theme === 'dark') {
    payload.theme = state.theme;
  }
  if (state.presetId) {
    payload.presetId = state.presetId;
  }
  const bytes = new TextEncoder().encode(JSON.stringify(payload));
  return `${HASH_PREFIX}${bytesToBase64Url(bytes)}`;
}

export function decodePlaygroundHash(hash: string): PlaygroundShareState | null {
  if (!hash || !hash.startsWith(HASH_PREFIX)) {
    return null;
  }
  try {
    const encoded = hash.slice(HASH_PREFIX.length);
    if (!encoded) return null;
    const json = new TextDecoder().decode(base64UrlToBytes(encoded));
    const parsed = JSON.parse(json) as Partial<PlaygroundShareState>;
    if (!parsed || typeof parsed.dsl !== 'string') {
      return null;
    }
    const result: PlaygroundShareState = { dsl: parsed.dsl };
    if (parsed.theme === 'light' || parsed.theme === 'dark') {
      result.theme = parsed.theme;
    }
    if (typeof parsed.presetId === 'string' && parsed.presetId.length > 0) {
      result.presetId = parsed.presetId;
    }
    return result;
  } catch {
    return null;
  }
}
