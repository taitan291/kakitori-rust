import { defineConfig, devices } from "@playwright/test";

// 先に、リポジトリのいちばん上で bash scripts/build-release.sh をしておく（dist/ を配る）
export default defineConfig({
  testDir: "tests",
  fullyParallel: true,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? "github" : "list",
  use: {
    baseURL: "http://localhost:4173",
    trace: "off",
    // 入っている Chromium を使うとき（npx playwright install をしない環境）
    ...(process.env.PW_CHROMIUM
      ? { launchOptions: { executablePath: process.env.PW_CHROMIUM } }
      : {}),
  },
  webServer: {
    command: "node serve.mjs ../dist 4173",
    url: "http://localhost:4173",
    reuseExistingServer: !process.env.CI,
  },
  projects: [
    {
      name: "ipad",
      use: { ...devices["iPad (gen 7)"], browserName: "chromium" },
    },
    {
      name: "iphone",
      use: { ...devices["iPhone 13"], browserName: "chromium" },
    },
    { name: "desktop", use: { ...devices["Desktop Chrome"] } },
  ],
});
