"""Exercise the actual archives without resolving our crates from the checkout."""
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target"
NAMES = ["llm-guard-core", "llm-guard-credentials", "llm-guard-providers"]


def check(ok, detail):
    if not ok:
        raise SystemExit(detail)


def verify(work):
    workspace = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]
    version = workspace["version"]
    deps, patches = [], []
    source = work / "src/bin"
    source.mkdir(parents=True)
    for name in NAMES:
        directory = f"{name}-{version}"
        with tarfile.open(TARGET / "package" / (directory + ".crate")) as package:
            for entry in package:
                check(entry.isfile() and entry.name.startswith(directory + "/"),
                      "unexpected link or path in " + name)
            package.extractall(work, filter="data")
        crate = work / directory
        meta = tomllib.loads((crate / "Cargo.toml").read_text())
        pkg = meta["package"]
        check(pkg["name"] == name and pkg["version"] == version
              and pkg["rust-version"] == workspace["rust-version"]
              and pkg["license"] == "MIT" and pkg["repository"] == workspace["repository"],
              "metadata mismatch in " + name)
        check((crate / "LICENSE").read_bytes() == (ROOT / "LICENSE").read_bytes(),
              "wrong license in " + name)
        if name == NAMES[0]:
            for path in ("keywords.txt", "patterns.json", "bundled.v1.json"):
                check((crate / "rules" / path).read_bytes() == (ROOT / "rules" / path).read_bytes(),
                      "inconsistent packaged rules")
        if name == NAMES[-1]:
            for dep in NAMES[:2]:
                check(meta["dependencies"][dep]["version"] == version,
                      "update local dependency version for " + dep)
        examples = re.findall(r"^`{3}rust\n(.*?)^`{3}$", (crate / "README.md").read_text(), re.M | re.S)
        check(len(examples) == 1, "expected one consumer example in " + name)
        (source / (name + ".rs")).write_text(examples[0])
        deps.append(f'{name} = "={version}"')
        patches.append(f'{name} = {{ path = "{directory}" }}')

    (work / "Cargo.toml").write_text("\n".join([
        "[workspace]", "[package]", 'name = "archive-consumer"', 'edition = "2021"',
        'version = "0.0.0"', "[dependencies]", *deps, "[patch.crates-io]", *patches, ""
    ]))
    shutil.copyfile(ROOT / "Cargo.lock", work / "Cargo.lock")
    for toolchain in ("stable", workspace["rust-version"] + ".0"):
        cargo = subprocess.check_output(["rustup", "which", "--toolchain", toolchain, "cargo"],
                                        text=True).strip()
        env = dict(os.environ, PATH=str(Path(cargo).parent) + os.pathsep + os.environ["PATH"],
                   CARGO_NET_OFFLINE="true", CARGO_TARGET_DIR=str(TARGET / ("consumer-" + toolchain)))
        for key in ("RUSTC", "RUSTDOC"):
            env.pop(key, None)
        tree = subprocess.check_output([cargo, "tree", "--offline", "-p", NAMES[0],
                                        "--edges", "normal", "--prefix", "none"], cwd=work, env=env, text=True)
        for dep in ("reqwest", "tokio", "rig-core", "security-framework", *NAMES[1:]):
            check(not re.search("^" + dep + " ", tree, re.M), "unexpected core dependency " + dep)
        for name in NAMES:
            subprocess.run([cargo, "run", "--locked", "--quiet", "--bin", name],
                           cwd=work, env=env, check=True)
        print(f"All three packaged README examples passed with {toolchain}", flush=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=TARGET) as tmp:
        verify(Path(tmp))
