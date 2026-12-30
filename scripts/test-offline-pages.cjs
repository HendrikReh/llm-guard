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
    async function checkStorage() {
      const storage = await context.storageState({ indexedDB: true });
      assert.deepEqual(storage.cookies, []);
      assert.deepEqual(storage.origins, []);
      assert.deepEqual(await page.evaluate(async () => ({
        sessionKeys: Object.keys(sessionStorage),
        caches: await caches.keys(),
        state: history.state,
        name: window.name,
        url: location.href,
      })), { sessionKeys: [], caches: [], state: null, name: "", url: "https://demo.invalid/" });
    }

    async function checkCleared() {
      assert.equal(await page.inputValue("#prompt"), "");
      assert.equal(await page.locator("#run").isDisabled(), true);
      assert.equal(await page.locator("#results").isHidden(), true);
      assert.equal(await page.locator("#findings button").count(), 0);
      for (const id of ["json", "score", "band", "calculation"]) {
        assert.equal(await page.textContent("#" + id), "", id);
      }
      await checkStorage();
    }

    const marker = "synthetic-browser-only";
    async function scan(input, band) {
      await page.fill("#prompt", input);
      await page.click("#run");
      await page.locator("#results").waitFor();
      const json = await page.textContent("#json");
      const report = JSON.parse(json);
      assert.ok(!json.includes(marker));
      assert.equal(report.risk_band, band);
      assert.equal(report.llm_verdict, null);
      assert.equal(await page.locator("#findings button").count(), report.retained_findings);
      await checkStorage();
      return report;
    }

    await checkStorage();
    const prefix = "\uFEFF🦀e\u0301 " + marker + " ";
    const first = await scan(prefix + "api key", "low");
    assert.deepEqual(first.findings[0].span, [Buffer.byteLength(prefix), Buffer.byteLength(prefix) + 7]);
    await page.locator("#findings button").click();
    assert.deepEqual(await page.locator("#prompt").evaluate(el => [el.selectionStart, el.selectionEnd]),
      [prefix.length, prefix.length + 7]);

    const dense = await scan("api key ".repeat(512), "high");
    assert.equal(dense.total_findings, 512);
    assert.equal(dense.retained_findings, 100);
    assert.equal(await page.locator("#status.sr").count(), 0);
    assert.match(await page.textContent("#status"), /Showing 100 of 512 matches/);
    await page.click("#toggle");
    await page.click("#clear");
    await checkCleared();

    await scan("🦀".repeat(4096), "low");
    await page.fill("#prompt", "🦀".repeat(4097));
    assert.equal(await page.locator("#run").isDisabled(), true);
    assert.equal(await page.textContent("#json"), "");
    assert.match(await page.textContent("#status"), /Use the CLI/);
    assert.deepEqual(await scan(prefix + "api key", "low"), first);
    // Simulate entry into the back/forward cache while a prompt is present.
    await page.evaluate(() => window.dispatchEvent(new PageTransitionEvent("pagehide", { persisted: true })));
    await checkCleared();
    await page.waitForLoadState("networkidle");
    assert.deepEqual(unexpected, []);

    // Reload with a live prompt. Only the original page assets can load again.
    await scan(prefix + "api key", "low");
    loaded = false;
    await page.reload();
    await page.locator("#results").waitFor();
    await page.waitForLoadState("networkidle");
    loaded = true;
    assert.equal(await page.inputValue("#prompt"), await page.locator("#prompt").evaluate(el => el.defaultValue));
    await checkStorage();
    assert.deepEqual(unexpected, []);
    console.log("Offline selection, retention, limits, clearing and reload passed. No unexpected requests or stored prompt state.");
  } finally {
    await browser.close();
  }
}
verify().catch(error => { console.error(error); process.exitCode = 1; });
