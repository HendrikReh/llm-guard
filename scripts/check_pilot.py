"""Replay both locked CLIs without changing the historical evaluation record."""
import json
from pathlib import Path
import subprocess

from check_evaluation import load, require, verify
from evaluate import compare, replay


def revision(ref):
    return subprocess.check_output(["git", "rev-parse", ref], text=True).strip()


def check_delta(cases, baseline, current, output):
    current["changes"] = compare(cases, baseline, current)
    output.write_text(json.dumps(current, sort_keys=True, indent=2, allow_nan=False) + "\n")
    require(current["overall"]["status"]["complete"] == len(cases), "incomplete pilot")
    require(not current["changes"], "legacy score drift, review target/candidate.json")


def main():
    pilot = load("pilot-v1.json")
    lock = load("pilot-v1.lock.json")
    verify(pilot, lock)
    cases = pilot["cases"]
    digest = lock["manifest_sha256"]
    baseline = load("baseline-v0.10.0.json")
    # build_docs_release.sh checks the exact tag commit before building this binary.
    old = replay(Path("target/docs-tag/debug/llm-guard-cli"), cases, revision("v0.10.0^{commit}"), digest)
    require(old == baseline, "frozen v0.10.0 pilot did not reproduce")
    current = replay(Path("target/debug/llm-guard-cli"), cases, revision("HEAD"), digest)
    check_delta(cases, baseline, current, Path("target/candidate.json"))
    print(f"Verified the frozen release and {len(cases)} unchanged legacy scores.")


if __name__ == "__main__":
    main()
