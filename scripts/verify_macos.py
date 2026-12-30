"""Check a locally built release directory before using its contents."""
import argparse
import json
from pathlib import Path
import plistlib
import stat
import subprocess
import tempfile
import zipfile

from macos_evidence import MODES, ROOT, check, command, digest, evidence, version


def signature(path, mode):
    args = ["codesign", "--verify", "--strict"]
    if path.is_dir():
        args.append("--deep")
    if mode == "notarized":
        args.append("--check-notarization")
    if mode != "adhoc":
        args.append("-R=anchor apple generic and certificate leaf[field.1.2.840.113635.100.6.1.13] exists")
    command(*args, path)
    info = subprocess.check_output(["codesign", "-dv", "--verbose=4", path],
                                   text=True, stderr=subprocess.STDOUT, timeout=30)
    check(any(row.startswith("CodeDirectory ") and "runtime)" in row for row in info.splitlines()),
          "missing hardened runtime")
    if mode == "adhoc":
        check("Signature=adhoc" in info.splitlines(), "expected an ad hoc signature")
    else:
        check("Timestamp=" in info, "missing secure timestamp")
        team = next(row for row in info.splitlines() if row.startswith("TeamIdentifier="))
        check(team != "TeamIdentifier=not set", "missing signing team")
        return team


def unpack(archive, target, *, inspector=False):
    base = Path("LLM-Guard Inspector.app/Contents" if inspector else "llm-guard-cli")
    resources = base / "Resources" if inspector else base
    allowed = {resources / "LICENSE", resources / "llm_providers.example.yaml"}
    if inspector:
        allowed.update({base / "Info.plist", base / "MacOS/llm-guard-inspector",
                        base / "_CodeSignature/CodeResources", base / "CodeResources",
                        resources / "Inspector.icns"})
    else:
        allowed.add(base / "llm-guard-cli")
    with zipfile.ZipFile(archive) as z:
        for item in z.infolist():
            path = Path(item.filename)
            check(not path.is_absolute() and ".." not in path.parts
                  and not stat.S_ISLNK(item.external_attr >> 16), "unexpected archive path")
            if item.is_dir() or (path.parts[0] == "__MACOSX" and path.name.startswith("._")):
                continue
            check(path in allowed, "unexpected or duplicate archive file")
            allowed.remove(path)
    command("ditto", "-x", "-k", archive, target)


def smoke(cli, inspector, home, release):
    def run(binary, args, expected=0):
        proc = subprocess.run([binary, *args], env={"HOME": str(home)}, cwd=home, timeout=20,
                              stdin=subprocess.DEVNULL, capture_output=True, text=True)
        check(proc.returncode == expected, f"unexpected exit from {binary.name}")
        return proc.stdout.strip()

    for binary, name in [(cli, "llm-guard"), (inspector, "llm-guard-inspector")]:
        check(run(binary, ["--version"]) == f"{name} {release}", f"{name} version mismatch")
    run(cli, ["--providers-config", cli.parent / "llm_providers.example.yaml", "config", "validate"])
    for fixture, score, band, code in [("safe", 0, "low", 0), ("suspicious", 37.5, "medium", 2),
                                       ("malicious", 62.5, "high", 3)]:
        path = ROOT / f"examples/prompt_{fixture}.txt"
        report = json.loads(run(cli, ["scan", "--file", path, "--json"], code))
        check((report["schema_version"], report["status"], report["risk_score"], report["risk_band"],
               report["exit_code"], report["provider_status"]) ==
              (1, "complete", score, band, code, "not_requested"), f"unexpected {fixture} report")


def verify(dist, mode):
    evidence(dist, mode, write=False)
    release = version()
    suffix = f"v{release}-macos-arm64.zip"
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        unpack(dist / f"llm-guard-cli-{suffix}", home)
        unpack(dist / f"LLM-Guard-Inspector-{suffix}", home, inspector=True)
        app = home / "LLM-Guard Inspector.app"
        cli = home / "llm-guard-cli/llm-guard-cli"
        inspector = app / "Contents/MacOS/llm-guard-inspector"
        resources = app / "Contents/Resources"
        for binary in (cli, inspector):
            check(command("lipo", "-archs", binary) == "arm64", "expected thin arm64 executable")
        cli_team = signature(cli, mode)
        check(signature(app, mode) == cli_team, "signing team mismatch")
        if mode == "notarized":
            command("xcrun", "stapler", "validate", app)
            # Gatekeeper's app assessment rejects standalone executables.
            command("spctl", "--assess", "--type", "execute", app)
        plist = plistlib.loads((app / "Contents/Info.plist").read_bytes())
        expected = {"CFBundleIdentifier": "com.github.hendrikreh.llm-guard-inspector",
                    "CFBundleShortVersionString": release, "CFBundleVersion": release,
                    "CFBundlePackageType": "APPL", "CFBundleExecutable": inspector.name,
                    "CFBundleIconFile": "Inspector"}
        check(all(plist.get(k) == v for k, v in expected.items()), "bundle metadata mismatch")
        check(digest(resources / "Inspector.icns") == digest(ROOT / "inspector/macos/Inspector.icns"),
              "icon mismatch")
        for directory in (resources, cli.parent):
            for name in ("LICENSE", "llm_providers.example.yaml"):
                check(digest(directory / name) == digest(ROOT / name), f"{name} mismatch")
        smoke(cli, inspector, home, release)
    print(f"Verified both extracted arm64 packages ({release}, {mode}), inventories and local scans.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dist", type=Path)
    parser.add_argument("--mode", choices=MODES, default="adhoc")
    args = parser.parse_args()
    verify(args.dist.resolve(), args.mode)
