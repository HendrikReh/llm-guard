"""Generate and recheck local macOS package inventories against a trusted checkout."""
import argparse
import hashlib
import json
from pathlib import Path
import platform
import re
import subprocess
import tomllib
from urllib.parse import quote

ROOT = Path(__file__).resolve().parents[1]
TARGET = "aarch64-apple-darwin"
PRODUCTS = {"llm-guard-cli": "Cargo.toml", "llm-guard-inspector": "inspector/Cargo.toml"}
MODES = ("adhoc", "developer-id", "notarized")


def check(ok, message):
    if not ok:
        raise ValueError(message)


def command(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True, timeout=120).strip()


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def version(root=ROOT):
    workspace = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]
    release = workspace["package"]["version"]
    check(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", release), "expected a numeric release version")
    for directory in [*workspace["members"], "inspector"]:
        package = tomllib.loads((root / directory / "Cargo.toml").read_text())["package"]
        declared = package["version"]
        check(declared == release or (directory != "inspector" and declared == {"workspace": True}),
              f"manifest version mismatch in {directory}")
    for manifest in PRODUCTS.values():
        lock = (root / manifest).with_suffix(".lock")
        for entry in tomllib.loads(lock.read_text())["package"]:
            if "source" not in entry:
                check(entry["version"] == release, f"local version mismatch in {lock.name}")
    return release


def inventory(name, manifest, release):
    # Traverse the actual target graph. A lockfile alone includes dev and foreign targets.
    lock = (ROOT / manifest).with_suffix(".lock")
    packages = tomllib.loads(lock.read_text())["package"]
    lookup = {(p["name"], p["version"]): p for p in packages}
    check(len(lookup) == len(packages), "ambiguous package origins")
    tree = command("cargo", "tree", "--locked", "--manifest-path", manifest, "-p", name,
                   "--target", TARGET, "--edges", "normal,build", "--prefix", "depth",
                   "--format", "\t{p}\t{l}")
    nodes, edges, stack = {}, {}, []
    for line in tree.splitlines():
        depth, package, license_text = line.removesuffix(" (*)").split("\t")
        depth = int(depth)
        crate, ver, *_ = package.split()
        ver = ver.removeprefix("v")
        entry = lookup[crate, ver]
        ref = f"{crate}@{ver}"
        component = {"type": "application" if depth == 0 else "library",
                     "name": crate, "version": ver, "bom-ref": ref}
        if "source" in entry:
            check(entry["source"] == "registry+https://github.com/rust-lang/crates.io-index",
                  f"review non-registry component {ref}")
            component["purl"] = f"pkg:cargo/{crate}@{quote(ver)}"
            component["hashes"] = [{"alg": "SHA-256", "content": entry["checksum"]}]
        if license_text:
            component["properties"] = [{"name": "cargo:license", "value": license_text}]
        nodes[ref] = component
        edges.setdefault(ref, set())
        if depth:
            edges[stack[depth - 1]].add(ref)
        stack[depth:] = [ref]
    product = nodes.pop(f"{name}@{release}")
    check(nodes and product["type"] == "application", "empty or incorrect Cargo graph")
    return {"bomFormat": "CycloneDX", "specVersion": "1.6", "version": 1,
            "metadata": {"component": product, "properties": [
                {"name": "cargo:target", "value": TARGET},
                {"name": "cargo:edges", "value": "normal,build"}]},
            "components": [nodes[key] for key in sorted(nodes)],
            "dependencies": [{"ref": key, "dependsOn": sorted(edges[key])} for key in sorted(edges)]}


def encode(record):
    return json.dumps(record, sort_keys=True, indent=2) + "\n"


def evidence(dist, mode, write):
    release = version()
    check(platform.system() == "Darwin" and platform.machine() == "arm64", "requires Apple Silicon macOS")
    revision = command("git", "rev-parse", "HEAD")
    dirty = bool(command("git", "status", "--porcelain", "--untracked-files=normal"))
    check(mode == "adhoc" or not dirty, "distribution requires a clean commit")
    artifacts = {}
    for product, manifest in PRODUCTS.items():
        stem = "LLM-Guard-Inspector" if product.endswith("inspector") else product
        basename = f"{stem}-v{release}-macos-arm64"
        archive = dist / (basename + ".zip")
        sbom = dist / (basename + ".cdx.json")
        contents = encode(inventory(product, manifest, release))
        if write:
            sbom.write_text(contents)
        check(not sbom.is_symlink() and sbom.read_text() == contents, f"SBOM mismatch for {product}")
        for path in (archive, sbom):
            check(path.is_file() and not path.is_symlink(), f"missing regular file {path.name}")
            artifacts[path.name] = digest(path)

    record = {"schema_version": 1, "type": "unsigned-local-build", "revision": revision,
              "dirty": dirty, "version": release, "signing": mode, "target": TARGET,
              "macos": platform.mac_ver()[0], "rustc": command("rustc", "-V"),
              "cargo": command("cargo", "-V"), "build": "cargo build --locked --release",
              "inputs_sha256": {p: digest(ROOT / p) for p in
                                ("Cargo.lock", "inspector/Cargo.lock", "Cargo.toml", "inspector/Cargo.toml")},
              "artifacts_sha256": artifacts.copy()}
    provenance = dist / "provenance.json"
    if write:
        provenance.write_text(encode(record))
    check(not provenance.is_symlink() and provenance.read_text() == encode(record), "provenance mismatch")
    artifacts[provenance.name] = digest(provenance)
    checksums = dist / "SHA256SUMS"
    expected = "".join(f"{artifacts[key]}  {key}\n" for key in sorted(artifacts))
    if write:
        checksums.write_text(expected)
    check(not checksums.is_symlink() and checksums.read_text() == expected, "checksum manifest mismatch")
    check({p.name for p in dist.iterdir()} == set(artifacts) | {checksums.name},
          "unexpected distribution contents")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["version", "record"])
    parser.add_argument("directory", nargs="?", type=Path)
    parser.add_argument("--mode", choices=MODES, default="adhoc")
    args = parser.parse_args()
    if args.action == "version":
        print(version())
    elif args.directory:
        evidence(args.directory, args.mode, write=True)
    else:
        parser.error("supply the distribution directory")
