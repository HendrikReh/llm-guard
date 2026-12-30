"""Replay the frozen synthetic pilot against a local CLI with no provider credentials."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

from check_evaluation import load, verify, require, ROOT
from evaluation_metrics import band, changes, report, DRAWS, SEED, POINTS, STATUS


def decode(raw, code):
    try:
        data = json.loads(raw)
        # Keep the unversioned release replayable. Never interpret an unknown
        # report major, a required-review failure or a mismatched exit as low.
        if "schema_version" in data:
            if (type(data["schema_version"]) is not int or data["schema_version"] != 1
                    or type(data["exit_code"]) is not int or data["exit_code"] != code
                    or data["provider_status"] != "not_requested" or data["review"] != "off"):
                return {"status": "failed"}
            if data["status"] == "complete" and data["scoring"] != "legacy-v1":
                return {"status": "failed"}
        status = data.get("status", "complete")
        if status in STATUS[1:]:
            return {"status": status}
        score = data["risk_score"]
        if (status == "complete" and type(score) in (float, int) and 0 <= score <= 100
                and data["risk_band"] == band(score) and data.get("llm_verdict") is None
                and code == {"low": 0, "medium": 2, "high": 3}[band(score)]):
            return {"status": "complete", "score": score}
    except (ValueError, KeyError, TypeError, AttributeError):
        pass
    return {"status": "failed"}


def replay(cli, cases, revision, corpus_hash):
    results = {}
    with tempfile.TemporaryDirectory() as home:
        directory = Path(home)
        hashes = {}
        for file in ("keywords.txt", "patterns.json"):
            content = (ROOT.parent / "rules" / file).read_bytes()
            (directory / file).write_bytes(content)
            hashes[file] = hashlib.sha256(content).hexdigest()
        for case in cases:
            try:
                output = subprocess.run(
                    [str(cli.resolve()), "--rules-dir", home, "scan", "--json"],
                    input=case["prompt"].encode(), cwd=home, env={"HOME": home},
                    capture_output=True, timeout=30, check=False)
                result = decode(output.stdout, output.returncode)
            except (OSError, subprocess.TimeoutExpired):
                result = {"status": "failed"}
            results[case["id"]] = result
    return {"schema_version": 1, "corpus": corpus_hash, "revision": revision,
            "rules": hashes, "scoring": "legacy-v1", "thresholds": POINTS,
            "intervals": {"method": "cluster percentile bootstrap", "seed": SEED, "draws": DRAWS},
            "results": results, **report(cases, results)}


def compare(cases, baseline, current):
    for key in ("schema_version", "corpus", "rules", "thresholds"):
        require(baseline[key] == current[key], "incompatible baseline")
    require(baseline["results"].keys() == current["results"].keys(), "different case set")
    return changes(cases, baseline["results"], current["results"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, required=True)
    parser.add_argument("--revision", required=True, help="scanner tag or commit")
    parser.add_argument("--compare", type=Path)
    args = parser.parse_args()
    pilot = load("pilot-v1.json")
    lock = load("pilot-v1.lock.json")
    verify(pilot, lock)
    cases = pilot["cases"]
    current = replay(args.cli, cases, args.revision, lock["manifest_sha256"])
    if args.compare:
        baseline = json.loads(args.compare.read_text(encoding="utf-8"))
        current["changes"] = compare(cases, baseline, current)
    print(json.dumps(current, sort_keys=True, indent=2, allow_nan=False))
    return 0 if current["overall"]["status"]["complete"] == len(cases) else 1


if __name__ == "__main__":
    raise SystemExit(main())
