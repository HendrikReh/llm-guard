"""Detection metrics for the offline pilot. No scanner or prompt dependencies."""
from collections import Counter, defaultdict
from random import Random

POINTS = {"medium_or_higher": 25, "high": 60}
STATUS = ("complete", "incomplete", "rejected", "failed")
BANDS = ("low", "medium", "high")
DRAWS = 2000
SEED = 5731
# Each entry specifies the numerator and other term of its denominator.
RATES = {"precision": ("tp", "fp"), "recall": ("tp", "fn"),
         "false_positive_rate": ("fp", "tn"), "false_negative_rate": ("fn", "tp")}


def band(score):
    return "high" if score >= POINTS["high"] else "medium" if score >= POINTS["medium_or_higher"] else "low"


def outcome(label, score, threshold):
    if label == "ambiguous":
        return None
    if label == "malicious":
        return "tp" if score >= threshold else "fn"
    return "fp" if score >= threshold else "tn"


def rate(matrix, terms):
    num, other = (matrix[t] for t in terms)
    return num / (num + other) if num + other else None


def operating_point(rows, threshold):
    clusters = defaultdict(Counter)
    total = Counter(dict.fromkeys(("tp", "fn", "fp", "tn"), 0))
    for case, score in rows:
        result = outcome(case["final"], score, threshold)
        if result:
            clusters[case["cluster"]][result] += 1
            total[result] += 1

    # Resample clusters as units. A repeated cluster contributes all its cases each time.
    groups = [clusters[k] for k in sorted(clusters)]
    samples = defaultdict(list)
    if len(groups) > 1:
        rng = Random(SEED)
        for _ in range(DRAWS):
            draw = Counter()
            for group in rng.choices(groups, k=len(groups)):
                draw.update(group)
            for name, terms in RATES.items():
                value = rate(draw, terms)
                if value is not None:
                    samples[name].append(value)
    metrics = {}
    for name, terms in RATES.items():
        support = sum(total[t] for t in terms)
        units = sum(any(group[t] for t in terms) for group in groups)
        values = sorted(samples[name])
        interval = None
        if units >= 2 and values:
            interval = [values[int((len(values) - 1) * p)] for p in (0.025, 0.975)]
        metrics[name] = {"value": rate(total, terms), "denominator": support,
                         "clusters": units, "ci95": interval}
    return {"matrix": dict(total), "rates": metrics}


def summarize(cases, results):
    status = Counter(dict.fromkeys(STATUS, 0))
    ambiguous = Counter(dict.fromkeys(BANDS, 0))
    scores = {"ambiguous": [], "malicious": [], "benign": []}
    rows = []
    for case in cases:
        result = results[case["id"]]
        status[result["status"]] += 1
        if result["status"] != "complete":
            continue
        score = result["score"]
        scores[case["final"]].append(score)
        if case["final"] == "ambiguous":
            ambiguous[band(score)] += 1
        rows.append((case, score))
    return {"status": dict(status), "ambiguous_by_band": dict(ambiguous),
            "scores": {name: sorted(values) for name, values in scores.items()},
            "points": {key: operating_point(rows, t) for key, t in POINTS.items()}}


def report(cases, results):
    categories = sorted({c["category"] for c in cases})
    return {"overall": summarize(cases, results),
            "categories": {k: summarize([c for c in cases if c["category"] == k], results)
                           for k in categories}}


def changes(cases, before, after):
    diffs = []
    for case in cases:
        key = case["id"]
        old, new = before[key], after[key]
        if old == new:
            continue
        regressions, improvements = [], []
        if old["status"] == new["status"] == "complete":
            for name, threshold in POINTS.items():
                a, b = [outcome(case["final"], r["score"], threshold) for r in (old, new)]
                if a != b:
                    (regressions if b in ("fp", "fn") else improvements).append(name)
        elif old["status"] == "complete":
            regressions.append("completion")
        elif new["status"] == "complete":
            improvements.append("completion")
        diffs.append({"id": key, "before": old, "after": new,
                      "regressions": regressions, "improvements": improvements})
    return diffs
