import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { defineConfig } from '@playwright/test';

const PORT = Number(process.env.FIGRA_E2E_PORT || 4174);
const BASE_URL = `http://127.0.0.1:${PORT}`;

function getFirefoxLaunchOptions(): { env?: Record<string, string> } | undefined {
  if (process.platform !== 'darwin' || process.env.CFFIXED_USER_HOME) {
    return undefined;
  }
  const isolatedHome = path.join(os.tmpdir(), 'figra-pw-firefox-home');
  fs.mkdirSync(isolatedHome, { recursive: true });
  return {
    env: {
      ...(process.env as Record<string, string>),
      CFFIXED_USER_HOME: isolatedHome,
    },
  };
}

export default defineConfig({
  testDir: './tests/e2e',
  timeout: 30_000,
  retries: process.env.CI ? 1 : 0,
  reporter: 'list',
  use: {
    baseURL: BASE_URL,
    viewport: { width: 1280, height: 800 },
    deviceScaleFactor: 1,
  },
  projects: [
    { name: 'chromium', use: { browserName: 'chromium' } },
    { name: 'webkit', use: { browserName: 'webkit' } },
    {
      name: 'firefox',
      use: {
        browserName: 'firefox',
        launchOptions: getFirefoxLaunchOptions(),
      },
    },
  ],
  webServer: {
    command: 'node tests/e2e/server.mjs',
    url: `${BASE_URL}/harness.html`,
    reuseExistingServer: !process.env.CI,
    timeout: 15_000,
  },
});
