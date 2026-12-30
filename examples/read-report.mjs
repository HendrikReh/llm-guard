// Node.js, no dependencies. Consume only the decision fields of a v1 scan.
// The producer's strict schema is intentionally separate from this reader.
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

function check(ok) {
  if (!ok) throw new Error("Unsupported or inconsistent scan report");
}

function decision(r) {
  check(r?.schema_version === 1);
  const { status, exit_code, review, provider_status } = r;
  const result = { status, exit_code, review, provider_status };
  check(["off", "optional", "required"].includes(review));
  if (status !== "complete") {
    check(exit_code === 1 && ["failed", "cancelled", "incomplete", "rejected"].includes(status));
    if (r.reason === "required_verdict") {
      check(status === "failed" && review === "required"
            && ["unavailable", "offline"].includes(provider_status));
    } else {
      const expected = status === "cancelled" ? "cancelled" : "not_run";
      check(provider_status === (review === "off" ? "not_requested" : expected));
    }
    // Never promote a nested local result or return score fields on failure.
    return result;
  }

  if (review === "off") check(provider_status === "not_requested");
  if (review === "optional") check(["available", "offline", "unavailable"].includes(provider_status));
  if (review === "required") check(provider_status === "available");

  // Classify in the producer's units. Thresholds can differ from the defaults.
  const fixed = r.scoring === "candidate-v2";
  check(fixed || r.scoring === "legacy-v1");
  const score = fixed ? r.score_hundredths : r.risk_score;
  const medium = fixed ? r.policy?.medium_hundredths : r.policy?.medium;
  const high = fixed ? r.policy?.high_hundredths : r.policy?.high;
  check([score, medium, high].every(fixed ? Number.isInteger : Number.isFinite));
  const maximum = fixed ? 10000 : 100;
  check(score >= 0 && score <= maximum && medium >= 0 && medium < high && high <= maximum);
  const band = score >= high ? "high" : score >= medium ? "medium" : "low";
  check(r.risk_band === band && exit_code === { low: 0, medium: 2, high: 3 }[band]);
  return { ...result, scoring: r.scoring, risk_band: band };
}

export function readScan(json, processExit) {
  const result = decision(JSON.parse(json));
  check(result.exit_code === processExit);
  return result;
}

export function readSnapshot(line) {
  check(line.endsWith("\n") && !line.slice(0, -1).includes("\n"));
  return decision(JSON.parse(line));
}

// Capture the scanner's exit before invoking this command. Syntax errors
// have no document. Diagnostics never copy untrusted JSON or prompt text.
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    check(process.argv.length === 3 && ["0", "1", "2", "3"].includes(process.argv[2]));
    const result = readScan(readFileSync(0, "utf8"), Number(process.argv[2]));
    console.log(JSON.stringify(result));
    process.exitCode = result.exit_code;
  } catch {
    console.error("No usable scan report");
    process.exitCode = 1;
  }
}
