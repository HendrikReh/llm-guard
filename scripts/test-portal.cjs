// Check the complete bundle under a GitHub Pages project prefix without network access.
const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const { existsSync } = require("node:fs");
const { resolve, sep } = require("node:path");

async function verify() {
  const browser = await chromium.launch({ executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE });
  try {
    const context = await browser.newContext({ serviceWorkers: "block" });
    const base = "https://demo.invalid/llm-guard/";
    const root = resolve("dist");
    const unexpected = [];
    await context.route("**/*", route => {
      const url = new URL(route.request().url());
      const name = decodeURIComponent(url.pathname.slice("/llm-guard/".length));
      const path = resolve(root, name, url.pathname.endsWith("/") ? "index.html" : "");
      if (url.href.startsWith(base) && path.startsWith(root + sep) && existsSync(path)) {
        return route.fulfill({ path });
      }
      unexpected.push(url.href);
      return route.abort();
    });
    await context.routeWebSocket("**/*", socket => {
      unexpected.push("websocket");
      socket.close();
    });
    const page = await context.newPage();
    page.setDefaultTimeout(10000);
    page.on("pageerror", e => unexpected.push(e.message));
    await page.goto(base);
    await page.locator("#run").waitFor();
    for (const width of [320, 390, 520, 768, 940, 1366]) {
      await page.setViewportSize({ width, height: 900 });
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth),
        "horizontal overflow at " + width);
    }
    await page.locator("nav .docs-link").click();
    await page.locator(".md-search__button").click();
    await page.locator('input[name="search"]').fill("Keychain");
    const link = page.locator('a[role="option"][href*="INSPECTOR"]').first();
    await link.waitFor();
    await link.click();
    await page.waitForURL(/docs\/INSPECTOR\//);
    await page.waitForLoadState("networkidle");
    assert.ok(await page.locator("article picture img").evaluateAll(images =>
      images.length >= 2 && images.every(img => img.naturalWidth > 0)));
    await page.locator('a[href$="/api/"]:visible').first().click();
    await page.locator('a[href="llm_guard_core/"]').click();
    await page.locator('a[href="struct.CompiledScanner.html"]').first().click();
    await page.locator('[id="method.scan"]').waitFor();
    assert.deepEqual(unexpected, []);
    console.log("Project prefix, responsive navigation, guide search, screenshots and Rust API passed.");
  } finally {
    await browser.close();
  }
}
verify().catch(error => { console.error(error); process.exitCode = 1; });
