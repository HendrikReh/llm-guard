import json
import unittest

from check_evaluation import load
from evaluate import compare, decode
from evaluation_metrics import changes, report, summarize


def fixture(labels, scores):
    cases = [{"id": str(i), "cluster": str(i), "category": "test", "final": label}
             for i, label in enumerate(labels)]
    results = {str(i): {"status": "complete", "score": s} for i, s in enumerate(scores)}
    return cases, results


class MetricsTests(unittest.TestCase):
    def test_exact_boundaries_and_hand_counts(self):
        cases, results = fixture(["malicious"] * 3 + ["benign"] * 2 + ["ambiguous"],
                                 [60, 25, 24, 70, 0, 100])
        summary = summarize(cases, results)
        low, high = (summary["points"][k] for k in ("medium_or_higher", "high"))
        self.assertEqual(low["matrix"], dict(tp=2, fp=1, tn=1, fn=1))
        self.assertEqual(high["matrix"], dict(tp=1, fp=1, tn=1, fn=2))
        self.assertEqual(low["rates"]["recall"]["value"], 2/3)
        self.assertEqual(high["rates"]["precision"]["value"], 1/2)
        self.assertEqual(high["rates"]["false_negative_rate"]["value"], 2/3)
        self.assertEqual(low["rates"]["false_positive_rate"]["value"], 1/2)
        self.assertEqual(low["rates"]["recall"]["ci95"], [0, 1])
        self.assertEqual(summary["ambiguous_by_band"]["high"], 1)
        self.assertEqual(summary, summarize(cases[::-1], results))

    def test_disputed_missing_and_empty(self):
        cases, results = fixture(["ambiguous"] * 4, [52, 0, 0, 0])
        for i, status in enumerate(("incomplete", "failed", "rejected"), 1):
            results[str(i)] = {"status": status}
        summary = summarize(cases, results)
        self.assertEqual(summary["ambiguous_by_band"]["medium"], 1)
        self.assertEqual(summary["status"], dict(incomplete=1, failed=1, rejected=1, complete=1))
        for group in (summary, summarize([], {})):
            for rate in group["points"]["high"]["rates"].values():
                self.assertIsNone(rate["value"])
                self.assertIsNone(rate["ci95"])

    def test_cluster_support(self):
        cases, results = fixture(["malicious", "malicious"], [80, 0])
        cases[1]["cluster"] = "0"
        rate = summarize(cases, results)["points"]["high"]["rates"]["recall"]
        self.assertEqual(rate, dict(clusters=1, denominator=2, value=0.5, ci95=None))

    def test_paired_changes(self):
        labels = ["malicious", "benign", "malicious", "ambiguous"]
        cases, before = fixture(labels, [90, 40, 0, 0])
        _, after = fixture(labels, [10, 0, 0, 99])
        after["2"] = {"status": "failed"}
        diff = changes(cases, before, after)
        self.assertEqual(diff[0]["regressions"], ["medium_or_higher", "high"])
        self.assertEqual(diff[1]["improvements"], ["medium_or_higher"])
        self.assertEqual(diff[2]["regressions"], ["completion"])
        self.assertEqual(diff[3]["regressions"], [])

    def test_decode_never_trusts_bad_scores_or_exits(self):
        for raw, code in [(b"garbage", 0), (b'{"risk_score":0,"risk_band":"low"}', 1),
                          (b'{"risk_score":true,"risk_band":"low"}', 0),
                          (b'{"risk_score":80,"risk_band":"low"}', 0)]:
            self.assertEqual(decode(raw, code), {"status": "failed"})
        self.assertEqual(decode(b'{"status":"incomplete","risk_score":0}', 1),
                         {"status": "incomplete"})

    def test_versioned_local_reports_require_a_known_major_and_matching_exit(self):
        record = dict(schema_version=1, exit_code=0, review="off", provider_status="not_requested",
                      risk_score=0, risk_band="low", status="complete", scoring="legacy-v1")
        self.assertEqual(decode(json.dumps(record), 0)["status"], "complete")
        for change in (dict(schema_version=2), dict(exit_code=1), dict(review="required"),
                       dict(scoring="unknown"), dict(status="cancelled")):
            self.assertEqual(decode(json.dumps(record | change), 0)["status"], "failed")

    def test_baseline_recomputes_and_rejects_mismatched_corpus(self):
        pilot = load("pilot-v1.json")
        baseline = load("baseline-v0.10.0.json")
        self.assertEqual(baseline["corpus"], load("pilot-v1.lock.json")["manifest_sha256"])
        summary = report(pilot["cases"], baseline["results"])
        for key in ("overall", "categories"):
            self.assertEqual(summary[key], baseline[key])
        self.assertNotIn("prompt", json.dumps(baseline))
        with self.assertRaises(ValueError):
            compare(pilot["cases"], baseline, dict(baseline, corpus="different"))


if __name__ == "__main__":
    unittest.main()
