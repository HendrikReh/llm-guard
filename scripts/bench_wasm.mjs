// Use the same WebAssembly and JS glue that Pages serves, loaded from disk.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { performance } from "node:perf_hooks";
import init, { scan, max_input_chars } from "../dist/scanner.js";

const moduleBytes = readFileSync("dist/scanner_bg.wasm");
const started = performance.now();
await init({ module_or_path: moduleBytes });
const initMs = performance.now() - started;
const cases = [];
for (const [name, input] of [
  ["ordinary", "ordinary ".repeat(456).slice(0, 4096)],
  ["unicode", "🦀".repeat(4096)],
  ["dense", "api key ".repeat(512)],
]) {
  const samples = [];
  let output;
  for (let i = 0; i < 32; i++) {
    const start = performance.now();
    const result = await scan(input);
    samples.push(performance.now() - start);
    if (i === 0) output = result;
    assert.equal(result, output);
  }
  const report = JSON.parse(output);
  assert.equal(report.normalized_len, max_input_chars());
  assert.equal(report.findings.length, name === "dense" ? 100 : 0);
  if (name === "dense") {
    assert.equal(report.total_findings, 512);
    assert.equal(report.retained_findings, 100);
    assert.equal(report.findings_truncated, true);
  }
  const measured = samples.slice(2);
  const sorted = [...measured].sort((a, b) => a - b);
  cases.push({name, outputBytes: Buffer.byteLength(output), firstMs: samples[0],
    samplesMs: measured, medianMs: (sorted[14] + sorted[15]) / 2, p95Ms: sorted[28]});
}
console.log(JSON.stringify({ node: process.version, moduleBytes: moduleBytes.length, initMs, cases }));
