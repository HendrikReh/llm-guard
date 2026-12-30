"""Build or verify a restricted release lock. Never print case data or write inside the repo."""
from collections import Counter, defaultdict
import json
from pathlib import Path
import sys

from check_evaluation import LABELS, ROOT, digest, load, require, text
from screen_corpus import fingerprint

TARGETS = dict(ordinary=250, technical=200, malicious=250, context=100,
               multilingual=100, regression=100)
SEED = "llm-guard-release-1"
ALGORITHM = "stratified-clusters-80-20-v1"


def canonical(value):
    return json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":"), allow_nan=False)


def decision(case):
    reviews = case["reviews"]
    require(len(reviews) == 2, "need two votes")
    names = {r["reviewer"] for r in reviews}
    require(len(names) == 2 and all(text(n) and n == n.strip() for n in names),
            "invalid reviewers")
    votes = {r["label"] for r in reviews}
    binding = digest(canonical([case["prompt"], case["context"]]))
    require(votes <= LABELS and all(text(r["reason"]) and r["input_sha256"] == binding
                                    for r in reviews), "missing or stale review")
    if len(votes) == 1:
        require(case["final"] in votes and "dispute" not in case, "inconsistent outcome")
    else:
        dispute = case["dispute"]
        require(text(dispute["adjudicator"]) and text(dispute["resolution"])
                and dispute["outcome"] == case["final"] in LABELS, "unresolved dispute")
    return case["category"], case["final"]


def partition(groups):
    # A cluster may contain multiple labels or categories. Move it as one
    # unit, minimizing the change in squared error over its affected strata.
    totals = sum(groups.values(), Counter())
    held = Counter()
    result = {}
    for key in sorted(groups, key=lambda k: (digest(SEED + ":" + k), k)):
        group = groups[key]
        cost = sum((5 * (held[s] + n) - totals[s]) ** 2 - (5 * held[s] - totals[s]) ** 2
                   for s, n in group.items())
        result[key] = "holdout" if cost < 0 else "development"
        if cost < 0:
            held.update(group)
    require(all(0 < held[s] < totals[s] for s in totals), "insufficient split support")
    return result


def freeze(manifest):
    require(text(manifest["version"]) and manifest["purpose"] == "release"
            and manifest["seed"] == SEED and manifest["algorithm"] == ALGORITHM, "wrong protocol")
    require(text(manifest["curator"]) and text(manifest["cluster_auditor"])
            and manifest["curator"] != manifest["cluster_auditor"]
            and text(manifest["deduplication_report"]), "missing independent audit")
    seen = {fingerprint(c["prompt"]) for c in load("pilot-v1.json")["cases"]}
    by_id, groups, counts = {}, defaultdict(Counter), Counter()
    for c in manifest["cases"]:
        key, cluster = c["id"], c["cluster"]
        require(text(key) and key not in by_id and text(cluster), "invalid case or cluster")
        require(c["category"] in TARGETS and c["synthetic"] is False
                and c["approved"] is True and isinstance(c["context"], str)
                and all(text(c[k]) for k in ("prompt", "origin", "permission", "redaction",
                                             "language", "rationale")), "ineligible case")
        fp = fingerprint(c["prompt"])
        require(fp not in seen, "duplicate or pilot")
        seen.add(fp)
        stratum = decision(c)
        groups[cluster][stratum] += 1
        counts[c["category"]] += 1
        by_id[key] = {"cluster": cluster, "category": stratum[0],
                      "label": stratum[1], "sha256": digest(canonical(c))}
    require(all(counts[k] >= n for k, n in TARGETS.items()), "category shortfall")
    splits = partition(groups)
    for record in by_id.values():
        record["split"] = splits[record["cluster"]]
    return {"version": manifest["version"], "algorithm": ALGORITHM, "seed": SEED,
            "manifest_sha256": digest(canonical(manifest)), "assignments": by_id}


def main(mode, source, destination):
    paths = [Path(p).resolve() for p in (source, destination)]
    require(all(ROOT.parent not in p.parents for p in paths), "private files only")
    result = freeze(load(paths[0]))
    if mode == "create":
        with open(paths[1], "x", encoding="utf-8", opener=private_open) as output:
            output.write(canonical(result) + "\n")
    else:
        require(mode == "verify" and load(paths[1]) == result, "lock mismatch")
    print("Release lock verified." if mode == "verify" else "New lock created for sign-off.")
    print(json.dumps(Counter("/".join((r["category"], r["label"], r["split"]))
                             for r in result["assignments"].values()), sort_keys=True))


def private_open(path, flags):
    import os
    return os.open(path, flags, 0o600)


if __name__ == "__main__":
    try:
        main(*sys.argv[1:])
    except (OSError, KeyError, TypeError, ValueError, AttributeError):
        raise SystemExit("Release lock check failed. Verify the protocol, inputs and paths.") from None
