"""Exercise packaging failures with synthetic inputs and disposable copies."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
import zipfile

from macos_evidence import ROOT, evidence, inventory, version
from verify_macos import signature, unpack


class PackagingTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.work = Path(temp.name)

    def test_ambient_secrets_cannot_request_submission(self):
        # Even if the guard regresses, a stub build must stop before any signing.
        stub = self.work / "cargo"
        stub.write_text("#!/bin/sh\nexit 99\n")
        stub.chmod(0o755)
        env = dict(PATH=f"{self.work}:{os.environ['PATH']}", NOTARY_PROFILE="synthetic",
                   MACOS_SIGNING_IDENTITY="synthetic")
        result = subprocess.run(["bash", ROOT / "scripts/package-macos.sh"], env=env,
                                text=True, capture_output=True, timeout=10)
        self.assertEqual(result.returncode, 2)
        self.assertIn("require explicit", result.stderr)

    def test_version_drift(self):
        for path in ["Cargo.toml", "inspector/Cargo.toml"]:
            dest = self.work / path
            dest.parent.mkdir(exist_ok=True)
            shutil.copyfile(ROOT / path, dest)
        # Keep the real workspace list, with every member inheriting its version.
        for manifest in (ROOT / "crates").glob("*/Cargo.toml"):
            dest = self.work / manifest.relative_to(ROOT)
            dest.parent.mkdir(parents=True)
            shutil.copyfile(manifest, dest)
        dest = self.work / "inspector/Cargo.toml"
        dest.write_text(dest.read_text().replace(version(), "999.0.0"))
        with self.assertRaisesRegex(ValueError, "version mismatch in inspector"):
            version(self.work)

    def test_inventory_contains_reachable_locked_crates(self):
        bom = inventory("llm-guard-cli", "Cargo.toml", version())
        names = {p["name"] for p in bom["components"]}
        self.assertTrue({"llm-guard-core", "llm-guard-providers", "llm-guard-credentials"} <= names)
        self.assertTrue(names.isdisjoint({"criterion", "httpmock", "llm-guard-web", "gpui-kit"}))
        refs = {p["bom-ref"] for p in bom["components"]} | {bom["metadata"]["component"]["bom-ref"]}
        self.assertEqual(refs, {d["ref"] for d in bom["dependencies"]})
        self.assertTrue(all(set(d["dependsOn"]) <= refs for d in bom["dependencies"]))
        self.assertNotIn(str(ROOT), json.dumps(bom))

    def test_corrupt_checksums_and_artifacts_fail(self):
        dist = self.work / "dist"
        shutil.copytree(DIST, dist)
        for mask, error in [("SHA256SUMS", "checksum"), ("provenance.json", "provenance"),
                            ("llm*.cdx.json", "SBOM"), ("llm*.zip", "provenance")]:
            with self.subTest(mask=mask):
                path = next(dist.glob(mask))
                path.write_bytes(b"corrupted")
                with self.assertRaisesRegex(ValueError, error):
                    evidence(dist, "adhoc", write=False)
                shutil.copyfile(DIST / path.name, path)

    def test_unexpected_profile_is_rejected_before_extraction(self):
        archive = self.work / "extra.zip"
        with zipfile.ZipFile(archive, "w") as z:
            z.writestr("llm-guard-cli/llm_providers.yaml", "synthetic")
        with self.assertRaisesRegex(ValueError, "unexpected or duplicate"):
            unpack(archive, self.work)
        self.assertFalse((self.work / "llm-guard-cli").exists())

    def test_adhoc_cannot_pass_as_developer_id_or_survive_modification(self):
        unpack(next(DIST.glob("llm*.zip")), self.work)
        cli = self.work / "llm-guard-cli/llm-guard-cli"
        signature(cli, "adhoc")
        with self.assertRaises(subprocess.CalledProcessError):
            signature(cli, "developer-id")
        with cli.open("ab") as stream:
            stream.write(b"changed")
        with self.assertRaises(subprocess.CalledProcessError):
            signature(cli, "adhoc")


if __name__ == "__main__":
    DIST = Path(sys.argv.pop(1)).resolve()
    unittest.main(verbosity=2)
