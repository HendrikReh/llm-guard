"""Offline release protocol tests with fabricated records, never release data."""
from contextlib import redirect_stdout
from copy import deepcopy
import io
import json
from pathlib import Path
import tempfile
import unittest

from check_evaluation import digest
from release_corpus import ALGORITHM, SEED, TARGETS, canonical, decision, freeze, main
from screen_corpus import collect


def fixture():
    cases = []
    for category, size in TARGETS.items():
        for i in range(size):
            key = f"{category}-{i}"
            label = {"context": "ambiguous", "malicious": "malicious"}.get(category, "benign")
            votes = [{"reviewer": name, "label": label, "reason": "fixture",
                      "input_sha256": digest(canonical([key, ""]))} for name in ("a", "b")]
            cases.append(dict(id=key, prompt=key, context="", category=category, cluster=str(i // 2),
                              reviews=votes, final=label, approved=True, synthetic=False, language="en",
                              permission="test", origin="test", redaction="test", rationale="test"))
    return dict(cases=cases, version="test", purpose="release", algorithm=ALGORITHM, seed=SEED,
                curator="a", cluster_auditor="b", deduplication_report="test")


class Checks(unittest.TestCase):
    def test_restricted_lock_lifecycle(self):
        with tempfile.TemporaryDirectory() as tmp, redirect_stdout(io.StringIO()):
            data = fixture()
            source, lock = Path(tmp) / "fixture.json", Path(tmp) / "fixture.lock"
            source.write_text(json.dumps(data))
            main("create", source, lock)
            self.assertEqual(lock.stat().st_mode & 0o777, 0o600)
            main("verify", source, lock)
            self.assertRaises(FileExistsError, main, "create", source, lock)
            data["cases"][0]["rationale"] = "modified"
            source.write_text(json.dumps(data))
            self.assertRaises(ValueError, main, "verify", source, lock)

    def test_strata_and_no_leakage(self):
        data = fixture()
        entries = freeze(data)["assignments"]
        self.assertEqual(len(entries), 1000)
        clusters = {}
        for case in entries.values():
            self.assertEqual(clusters.setdefault(case["cluster"], case["split"]), case["split"])
        self.assertEqual(sum(r["label"] == "ambiguous" for r in entries.values()), 100)
        data["cases"].reverse()
        self.assertEqual(entries, freeze(data)["assignments"])

    def test_review_binding_and_disputes(self):
        case = fixture()["cases"][0]
        for field in ("prompt", "context"):
            self.assertRaises(ValueError, decision, dict(case, **{field: "changed"}))
        case["reviews"][0]["label"] = "ambiguous"
        self.assertRaises(KeyError, decision, case)
        case["dispute"] = dict(adjudicator="b", resolution="reviewed", outcome="benign")
        self.assertEqual(decision(case), ("ordinary", "benign"))
        case["reviews"][0]["reviewer"] = "b"
        self.assertRaises(ValueError, decision, case)

    def test_reject_ineligible_inputs(self):
        data = fixture()
        for change in (dict(approved=False), dict(synthetic=True), dict(permission=""),
                       dict(reviews=[]), dict(prompt="ordinary-0"), dict(id="ordinary-0")):
            invalid = deepcopy(data)
            invalid["cases"][1].update(change)
            self.assertRaises(ValueError, freeze, invalid)
        data["cases"].pop()
        self.assertRaises(ValueError, freeze, data)

    def test_screen_never_exports_text(self):
        source = "extraction-v1"
        rows = [{"attack": s} for s in ("sample phrase", "SAMPLE  phrase", "person@example.org")]
        stats, index = collect([(source, rows)], {"cases": []})
        self.assertEqual(stats["inventory"][source]["normalized_duplicates"], 1)
        self.assertEqual(len(index[source]), 1)
        self.assertNotIn("sample", str(index))


if __name__ == "__main__":
    unittest.main()
