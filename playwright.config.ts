import { defineConfig } from '@playwright/test';

const PORT = Number(process.env.FIGRA_E2E_PORT || 4174);
const BASE_URL = `http://127.0.0.1:${PORT}`;

export default defineConfig({
  testDir: './tests/e2e',
  timeout: 30_000,
  retries: process.env.CI ? 1 : 0,
  reporter: 'list',
  use: {
    baseURL: BASE_URL,
    browserName: 'chromium',
    viewport: { width: 1280, height: 800 },
    deviceScaleFactor: 1,
  },
  webServer: {
    command: 'node tests/e2e/server.mjs',
    url: `${BASE_URL}/harness.html`,
    reuseExistingServer: !process.env.CI,
    timeout: 15_000,
  },
});
