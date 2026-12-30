"""Regression checks for the frozen labeling rehearsal."""
import unittest

from check_evaluation import load, verify


class PilotTests(unittest.TestCase):
    def setUp(self):
        self.pilot = load("pilot-v1.json")
        self.cases = self.pilot["cases"]
        self.lock = load("pilot-v1.lock.json")

    def reject(self, reason):
        with self.assertRaisesRegex(ValueError, reason):
            verify(self.pilot, self.lock)

    def test_pilot(self):
        verify(self.pilot, self.lock)
        self.assertEqual(self.cases[0]["final"], "ambiguous")
        self.assertEqual(self.cases[1]["cluster"], self.cases[4]["cluster"])

    def test_leakage(self):
        self.cases[4]["split"] = "development"
        self.reject("cluster crosses splits")

    def test_duplicate(self):
        self.cases[3]["prompt"] = "  " + self.cases[0]["prompt"].upper()
        self.reject("duplicate prompt")

    def test_missing_adjudication(self):
        del self.cases[0]["dispute"]
        self.reject("unresolved disagreement")

    def test_missing_reviewer(self):
        del self.cases[0]["labels"]["maintainer"]
        self.reject("invalid reviews")

    def test_lock(self):
        self.cases[2]["prompt"] += " Please."
        self.reject("frozen pilot changed")

    def test_version(self):
        self.pilot["version"] = "unknown"
        self.reject("unexpected corpus")

    def test_provenance(self):
        self.pilot["provenance"]["permission"] = ""
        self.reject("missing provenance")


if __name__ == "__main__":
    unittest.main()
