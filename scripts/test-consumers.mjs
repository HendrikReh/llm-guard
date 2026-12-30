// Compare the actual released and current browser readers with the CLI sample.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { readScan, readSnapshot } from "../examples/read-report.mjs";

const fixtures = "crates/llm-guard-cli/tests/fixtures";
const text = path => readFileSync(path, "utf8");
const scans = JSON.parse(text(fixtures + "/v1/scan.json"));
const old = JSON.parse(text(fixtures + "/v0.10.0/low.json"));
const lines = path => text(path).trimEnd().split("\n").map(line => JSON.parse(line));
const core = lines("crates/llm-guard-core/tests/fixtures/report-v1.jsonl");
const tail = text(fixtures + "/v1/tail.jsonl").match(/[^\n]*\n/g);
assert.deepEqual(tail.map(line => readSnapshot(line).exit_code), [3, 0, 1]);
assert.throws(() => readSnapshot(tail[0].trimEnd()));
assert.throws(() => readSnapshot(tail[0] + tail[1]));

for (const record of [...Object.values(scans), ...core]) {
  const { exit_code, status } = record;
  if (exit_code === 64) continue; // Syntax errors have no document.
  const result = readScan(JSON.stringify(record), exit_code);
  assert.equal(result.status, status);
  assert.equal(result.provider_status, record.provider_status);
  assert.equal(result.risk_band, record.risk_band);
  assert.equal("risk_band" in result, status === "complete");
  const extra = { ...record, future_field: { value: 42 } };
  if (record.policy) extra.policy = { ...record.policy, future_limit: 99 };
  assert.deepEqual(readScan(JSON.stringify(extra), exit_code), result);
  assert.throws(() => readScan(JSON.stringify(record), exit_code === 0 ? 1 : 0));
}

const { low, required_failure } = scans;
const future = { ...low, schema_version: 2 };
const forged = { ...low, status: "failed" };
for (const invalid of [
  old, future, forged, { ...low, schema_version: "1" }, { ...low, schema_version: undefined },
  { ...low, status: "pending" }, { ...low, scoring: "unknown" }, { ...low, risk_score: true },
  { ...low, risk_score: 100 }, { ...low, risk_band: "other", exit_code: undefined },
  { ...low, policy: { medium: 60, high: 25 } }, { ...low, provider_status: "unknown" },
  { ...low, review: "required", provider_status: "offline" },
  { ...required_failure, status: "complete" }, { ...core[0], score_hundredths: 3500.5 },
]) {
  assert.throws(() => readScan(JSON.stringify(invalid), invalid.exit_code ?? 0));
}
const boundary = { ...core[0], policy: { medium_hundredths: 3501, high_hundredths: 7000 },
                   risk_band: "low", exit_code: 0 };
assert.equal(readScan(JSON.stringify(boundary), 0).risk_band, "low");
for (const [input, code, expected] of [
  [JSON.stringify(scans.high), 3, 3], [JSON.stringify(required_failure), 1, 1],
  ["", 64, 1], ["private-invalid-input", 0, 1], [JSON.stringify(future), 0, 1],
]) {
  const p = spawnSync(process.execPath, ["examples/read-report.mjs", String(code)], { input, encoding: "utf8" });
  assert.equal(p.status, expected);
  if (code === 3) assert.equal(JSON.parse(p.stdout).risk_band, "high");
  else if (code === 1) assert.deepEqual(JSON.parse(p.stdout), readScan(input, code));
  else {
    assert.equal(p.stdout, "");
    assert.equal(p.stderr, "No usable scan report\n");
  }
}

// Supply a minimal DOM and replace only the WASM import. Both versions use
// their own analyze(), rendering and error path. Never execute report text.
async function displays(source, record, prompt = "private-marker api key") {
  const nodes = new Map();
  const element = () => ({
    style: {}, value: "test", addEventListener() {}, append() {}, replaceChildren() {},
  });
  const byId = id => {
    if (!nodes.has(id)) nodes.set(id, element());
    return nodes.get(id);
  };
  byId("prompt").value = byId("prompt").defaultValue = prompt;
  const document = { getElementById: byId, addEventListener() {}, querySelectorAll: () => [], createElement: element };
  const engine = { default() {}, max_input_chars: () => 4096, scan: () => JSON.stringify(record) };
  const body = source.replace('await import("./scanner.js")', "mock");
  assert.notEqual(body, source);
  await runInNewContext("(async () => {\n" + body + "\n})()", { document, window: { addEventListener() {} }, TextEncoder, mock: engine });
  if (byId("results").hidden) {
    assert.match(byId("status").textContent, /Scan failed/);
    assert.equal(byId("json").textContent, "");
    return false;
  }
  assert.equal(byId("band").className, record.risk_band);
  assert.equal(byId("json").textContent, JSON.stringify(record));
  return true;
}

const released = text("target/docs-tag/app.js");
const current = text("site/app.js");
for (const [record, before, now] of [
  [old, true, false], [low, true, true], [{ ...low, added: 5 }, true, true],
  [future, true, false], [forged, true, false], [required_failure, false, false],
  [core[0], false, false], [core[1], false, false], [scans.high, false, false],
  [scans.medium, true, false],
  [{ ...low, risk_band: "other", exit_code: undefined }, true, false],
  [{ ...low, review: "required" }, true, false],
  [{ ...low, risk_score: 100 }, true, false],
  [{ ...low, policy: { medium: 10, high: 60 }, risk_band: "medium", exit_code: 2 }, true, true],
]) {
  assert.equal(await displays(released, record), before);
  assert.equal(await displays(current, record), now,
               "Unexpected source display for " + JSON.stringify([record.status, record.risk_band, record.risk_score]));
}
// Both endpoints must be UTF-8 boundaries, even within the byte limit.
assert.equal(await displays(current, low, "a".repeat(14) + "🦀api key"), false);
assert.equal(await displays(current, low, "a".repeat(20) + "🦀"), false);
// Do not render a partial, contradictory or over-disclosing local report.
for (const change of [
  { total_findings: 0 }, { retained_findings: 0 }, { disclosed_findings: 0 },
  { total_findings: 2 }, { findings_truncated: true }, { retained_findings: "1" },
  { total_findings: -1 }, { total_findings: 1.5, findings_truncated: true },
  { llm_verdict: { label: "safe" } }, { rules_sha256: "" }, { engine_version: undefined },
  { findings: [{ ...low.findings[0], excerpt: "private-marker" }] },
  { findings: [{ ...low.findings[0], span: [15, 23] }] },
]) {
  assert.equal(await displays(current, { ...low, ...change }), false, Object.keys(change)[0]);
}
console.log("Released and current browser readers, v1 CLI consumer and tail snapshots checked.");
