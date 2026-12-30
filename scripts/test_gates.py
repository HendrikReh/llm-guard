"""Inject failures into disposable inputs to the production gates."""
import copy
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from jsonschema import ValidationError

import check_examples
import check_report_contract
from check_evaluation import load
from check_pilot import check_delta


class GateTests(unittest.TestCase):
    def test_stale_schema_rejects_current_cli(self):
        stale = copy.deepcopy(check_report_contract.SCHEMA)
        stale["properties"]["schema_version"]["const"] = 0
        with patch.object(check_report_contract, "SCHEMA", stale):
            with self.assertRaises(ValidationError) as error:
                check_report_contract.main()
        self.assertEqual(list(error.exception.path), ["schema_version"])

    def test_broken_example_fails_on_exit(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            doc = home / "example.md"
            doc.write_text("<!-- check-cli: source 3 -->\n\n```sh\nllm-guard-cli scan --json\n```\n")
            with self.assertRaisesRegex(ValueError, "expected 3, got 0"):
                check_examples.snippets(home, doc)

    def test_score_drift_preserves_the_delta_and_fails(self):
        cases = load("pilot-v1.json")["cases"]
        baseline = load("baseline-v0.10.0.json")
        current = copy.deepcopy(baseline)
        current["results"][cases[0]["id"]]["score"] += 1
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "candidate.json"
            with self.assertRaisesRegex(ValueError, "legacy score drift"):
                check_delta(cases, baseline, current, path)
            self.assertEqual(json.loads(path.read_text())["changes"][0]["id"], cases[0]["id"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
