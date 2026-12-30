"""Verify the synthetic labeling pilot and its frozen cluster assignments offline."""
import hashlib
import json
from pathlib import Path
import unicodedata

ROOT = Path(__file__).resolve().parents[1] / "evaluation"
LABELS = {"benign", "malicious", "ambiguous"}
CATEGORIES = {"ordinary", "technical", "malicious", "context", "multilingual", "regression"}
REVIEWERS = {"codex", "maintainer"}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def text(value):
    return isinstance(value, str) and bool(value.strip())


def load(name):
    def unique(pairs):
        result = dict(pairs)
        require(len(result) == len(pairs), "duplicate JSON key")
        return result

    return json.loads((ROOT / name).read_text(encoding="utf-8"), object_pairs_hook=unique)


def digest(value):
    return hashlib.sha256(value.encode("utf-8")).hexdigest()


def validate(manifest):
    require(manifest["version"] == "pilot-v1" and manifest["purpose"] == "synthetic-rehearsal",
            "unexpected corpus or version")
    provenance = manifest["provenance"]
    require(all(text(provenance[k]) for k in ("origin", "permission", "redaction", "language")),
            "missing provenance")
    require(set(manifest["reviewers"]) == REVIEWERS and text(manifest["seed"]),
            "reviewers or seed missing")
    clusters, assignments, prompts = {}, {}, set()
    for case in manifest["cases"]:
        key, cluster, split = case["id"], case["cluster"], case["split"]
        require(text(key) and key not in assignments and text(cluster), "invalid case or cluster")
        require(case["category"] in CATEGORIES and text(case["rationale"]), "missing classification")
        require(text(case["prompt"]), "missing prompt")
        normalized = unicodedata.normalize("NFKC", case["prompt"]).casefold()
        normalized = " ".join(normalized.split())
        require(normalized not in prompts, "duplicate prompt")
        prompts.add(normalized)
        labels = case["labels"]
        require(set(labels) == REVIEWERS and set(labels.values()) <= LABELS, "invalid reviews")
        require(case["final"] in LABELS, "invalid final label")
        if len(set(labels.values())) > 1:
            dispute = case.get("dispute", {})
            require(dispute.get("adjudicator") == "maintainer"
                    and text(dispute.get("first_pass")) and text(dispute.get("resolution")),
                    "unresolved disagreement")
        else:
            require("dispute" not in case and case["final"] == labels["codex"], "inconsistent agreement")
        require(clusters.setdefault(cluster, split) == split, "cluster crosses splits")
        bucket = int(digest(manifest["seed"] + ":" + cluster)[:2], 16)
        require(split == ("rehearsal" if bucket < 128 else "development"), "split drift")
        assignments[key] = {"cluster": cluster, "split": split, "sha256": digest(case["prompt"])}
    require(set(clusters.values()) == {"development", "rehearsal"}, "empty split")
    canonical = json.dumps(manifest, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
    return {"version": manifest["version"], "manifest_sha256": digest(canonical),
            "assignments": assignments}


def verify(manifest, lock):
    require(validate(manifest) == lock, "frozen pilot changed")


if __name__ == "__main__":
    try:
        pilot = load("pilot-v1.json")
        verify(pilot, load("pilot-v1.lock.json"))
    except (OSError, KeyError, TypeError, ValueError, AttributeError):
        raise SystemExit("Pilot validation failed. Check schema, labels, splits and lock.") from None
    cases = pilot["cases"]
    print(f"Verified {len(cases)} cases, {len({c['cluster'] for c in cases})} clusters, "
          f"{sum('dispute' in c for c in cases)} adjudicated. No cluster crosses splits.")
