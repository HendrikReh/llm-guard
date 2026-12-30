// Serve only the static bundle from disk. Intercept every browser request.
const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const { readdirSync } = require("node:fs");
const { join } = require("node:path");

async function verify() {
  const browser = await chromium.launch({ executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE });
  try {
    const context = await browser.newContext({ serviceWorkers: "block" });
    const files = new Set(readdirSync("dist"));
    const unexpected = [];
    let loaded = false;
    await context.route("**/*", route => {
      const url = new URL(route.request().url());
      const file = url.pathname.slice(1) || "index.html";
      if (!loaded && url.origin === "https://demo.invalid" && files.has(file)
          && !url.search && route.request().method() === "GET") {
        return route.fulfill({ path: join("dist", file) });
      }
      unexpected.push(route.request().resourceType());
      return route.abort();
    });
    await context.routeWebSocket("**/*", socket => {
      unexpected.push("websocket");
      socket.close();
    });
    const page = await context.newPage();
    await page.goto("https://demo.invalid/");
    await page.locator("#results").waitFor();
    await page.waitForLoadState("networkidle");
    loaded = true;
    await context.setOffline(true);
    for (const [input, band] of [["ordinary", "low"], ["api key ".repeat(20), "high"], ["api key ".repeat(512), "high"]]) {
      await page.fill("#prompt", input);
      await page.click("#run");
      await page.locator("#results").waitFor();
      const report = JSON.parse(await page.textContent("#json"));
      assert.equal(report.risk_band, band);
      assert.equal(report.llm_verdict, null);
      if (input.length === 4096) {
        assert.equal(report.total_findings, 512);
        assert.equal(await page.locator("#findings button").count(), 100);
        assert.equal(await page.locator("#status.sr").count(), 0);
        assert.match(await page.textContent("#status"), /Showing 100 of 512 matches/);
      }
    }
    await page.click("#clear");
    await page.waitForLoadState("networkidle");
    assert.deepEqual(unexpected, []);
    console.log("Static assets loaded. Offline scans and clear made zero requests.");
  } finally {
    await browser.close();
  }
}
verify().catch(error => { console.error(error); process.exitCode = 1; });
