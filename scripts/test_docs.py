"""Regression checks for the documentation gates using disposable copies."""
import contextlib
import io
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import check_examples as examples
import check_portal as portal


class DocumentationChecks(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def test_examples_are_not_shell_commands_or_live_requests(self):
        for command in ["llm-guard-cli scan ; echo unexpected", "llm-guard-cli scan < /etc/hosts",
                        "llm-guard-cli scan --with-llm", "llm-guard-cli health --provider openai"]:
            with self.assertRaises(ValueError):
                examples.parse(command, self.root)

    def test_invalid_rule_and_config(self):
        for name, body, args in [
            ("patterns.json", '[{"id":"BAD","pattern":"(","weight":10,"description":"bad"}]',
             ["--rules-dir", ".", "list-rules", "--json"]),
            ("invalid.toml", "schema_version = 999", ["--config", "invalid.toml", "config", "validate"]),
        ]:
            (self.root / name).write_text(body)
            with self.assertRaises(ValueError):
                examples.run(self.root, examples.BINS["source"], args)

    def test_stale_reference(self):
        ref = self.root / "stale.md"
        ref.write_text("stale")
        with patch.object(examples, "REFERENCE", ref), patch("sys.argv", ["checker"]):
            with self.assertRaisesRegex(ValueError, "stale CLI help"):
                examples.main()

    def test_broken_fragments_and_search(self):
        for directory in ("docs", "api", "api/llm_guard_core", "api/llm_guard_credentials",
                          "api/llm_guard_providers"):
            (self.root / directory).mkdir(parents=True, exist_ok=True)
            (self.root / directory / "index.html").write_text('<h1 id="guide">Guide</h1>')
        index = self.root / "index.html"
        index.write_text('<a href="docs/#guide">Documentation</a>')
        search = self.root / "docs/search.json"
        search.write_text('{"items":[{"location":""}]}')
        with patch.object(portal, "SITE", self.root), contextlib.redirect_stdout(io.StringIO()):
            portal.check()
            for href in ("docs/#missing", "lost.css", "/escaped/"):
                index.write_text(f'<a href="{href}">Broken</a>')
                with self.assertRaises(SystemExit):
                    portal.check()
            index.write_text("OK")
            search.write_text('{"items":[]}')
            with self.assertRaises(SystemExit):
                portal.check()


if __name__ == "__main__":
    unittest.main()
