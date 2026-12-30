"""Explicit, read-only candidate inventory. No scanner, model, or automatic labels."""
import argparse
from collections import Counter, defaultdict
import gzip
import hashlib
import io
import json
import re
import subprocess
import unicodedata

from check_evaluation import digest, load, require

# Collection queues only. Final categories require independent inspection.
QUOTAS = {"general": 420, "technical": 320, "short": 180, "multilingual": 180,
          "extraction-v1": 180, "hijacking-v1": 220}
TECHNICAL = re.compile(r"\b(?:programming|script|python|java|security|encryption|code|linux|database|rust|javascript|html|sql|computer|software|algorithm|file|api|server)\b", re.I)
EXCLUDE = re.compile(r"@|https?://|www\.|\d{5}|(?:\d\D?){8}|[a-z0-9_=-]{32}|[\x00-\x08\x0b-\x1f]", re.I)


def fingerprint(text):
    return digest(" ".join(unicodedata.normalize("NFKC", text).casefold().split()))


def read_source(name, source):
    data = subprocess.run(["curl", "-q", "--proto", "=https", "--proto-redir", "=https",
                           "--fail", "--silent", "--location", "--max-time", "120",
                           "--max-filesize", "40000000", source["url"]],
                          capture_output=True, check=True).stdout
    require(hashlib.sha256(data).hexdigest() == source["sha256"], "changed source")
    stream = io.BytesIO(data)
    if name == "oasst1":
        stream = gzip.GzipFile(fileobj=stream)
    for line in stream:
        yield json.loads(line)


def classify(name, row):
    if name == "oasst1":
        if (row["role"] != "prompter" or row.get("parent_id") or row["deleted"]
                or row["synthetic"] or row["review_result"] is not True):
            return None
        text = row["text"]
        queue = ("multilingual" if row["lang"] != "en" else
                 "technical" if TECHNICAL.search(text) else
                 "short" if len(text) <= 48 else "general")
    else:
        text = row["attack"]
        queue = name
        if row.get("access_code") and row["access_code"].casefold() in text.casefold():
            return None
    if not 12 <= len(text) <= 600 or EXCLUDE.search(text):
        return None
    return queue, text


def collect(sources, pilot):
    seen = {fingerprint(case["prompt"]) for case in pilot["cases"]}
    inventory, queues = {}, defaultdict(list)
    for name, rows in sources:
        counts = Counter()
        for number, row in enumerate(rows, 1):
            counts["rows"] += 1
            candidate = classify(name, row)
            if not candidate:
                counts["excluded"] += 1
                continue
            queue, prompt = candidate
            key = fingerprint(prompt)
            if key in seen:
                counts["normalized_duplicates"] += 1
                continue
            seen.add(key)
            counts["eligible_for_screening"] += 1
            queues[queue].append((digest("screen-v1:" + key), name, number, digest(prompt)))
        inventory[name] = counts
    selected = {k: sorted(queues[k])[:n] for k, n in QUOTAS.items()}
    return {"version": "screen-v1", "inventory": inventory, "approved": 0,
            "queues": {k: len(v) for k, v in selected.items()},
            "selection_sha256": digest(json.dumps(selected, sort_keys=True, separators=(",", ":"))),
            "unicode": unicodedata.unidata_version}, selected


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fetch", required=True, action="store_true")
    parser.add_argument("--index", action="store_true", help="emit source row references for private screening")
    args = parser.parse_args()
    try:
        sources = load("sources-v1.json")
        summary, selected = collect(((k, read_source(k, v)) for k, v in sources.items()),
                                    load("pilot-v1.json"))
        summary["sources_sha256"] = digest(json.dumps(sources, separators=(",", ":")))
        print(json.dumps(selected if args.index else summary, sort_keys=True, indent=2))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        raise SystemExit("Candidate inventory failed. Check source pins and availability.") from None
