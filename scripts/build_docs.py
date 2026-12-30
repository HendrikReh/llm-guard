"""Assemble the guides in a disposable directory. Never build over site/ (demo source)."""
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
REPO = "https://github.com/HendrikReh/llm-guard"
PAGES = {p: p.relative_to(ROOT / "docs") for p in (ROOT / "docs").rglob("*.md")}
PAGES.update({ROOT / name: Path(name) for name in ("PRD.md", "PLAN.md", "RELEASE_NOTES.md")})
for source, dest in PAGES.items():
    if dest.name == "README.md":
        PAGES[source] = dest.with_name("index.md")
PAGES[ROOT / "README.md"] = Path("start.md")


def stage(source, dest, docs):
    def link(match):
        ref = match[1]
        path, sep, fragment = ref.partition("#")
        if not path or ":" in path:
            return match[0]
        target = (source.parent / path).resolve()
        name = target.relative_to(ROOT)
        if not target.exists():
            raise ValueError(f"{source.name} links to missing {name}")
        if target.is_dir() and target / "README.md" in PAGES:
            target /= "README.md"
        if target in PAGES:
            local = PAGES[target]
        elif name.parts[0] == "docs":
            local = Path("files") / name
            copy(target, docs / local)
        elif name.suffix in (".json", ".jsonl", ".toml", ".txt") or name.name == "llm_providers.example.yaml":
            local = Path("files") / name
            copy(target, docs / local)
        else:
            kind = "tree" if target.is_dir() else "blob"
            return f"]({REPO}/{kind}/main/{name}{sep}{fragment})"
        return f"]({os.path.relpath(local, dest.parent)}{sep}{fragment})"

    body = source.read_text(encoding="utf-8")
    if dest == Path("start.md"):
        # Drop the GitHub badges and duplicate link bar.
        body = "# Install and scan\n\n" + body[body.index("Scan a prompt or chat transcript"):]
    if dest == Path("index.md"):
        body = body.replace("[Try the browser scanner](https://hendrikreh.github.io/llm-guard/#scanner)",
                            '<a href="../#scanner">Try the browser scanner</a> · <a href="../api/">Rust API</a>')
    body = re.sub(r"\]\(([^)]+)\)", link, body)
    body = re.sub(r'(src(?:set)?=")(?:\.\./)?site/(inspector-[^"]+)', r'\1../\2', body)
    output = docs / dest
    output.parent.mkdir(exist_ok=True, parents=True)
    output.write_text(body, encoding="utf-8")


def copy(src, dest):
    dest.parent.mkdir(exist_ok=True, parents=True)
    shutil.copyfile(src, dest)


def finish_rustdoc(api):
    # With --no-deps rustdoc leaves links from tracing blanket impls unresolved.
    # Preserve the labels as plain text in the offline reference.
    external = re.compile(
        r'<a href="(?:dispatcher#setting-the-default-subscriber|super::Subscriber|'
        r'crate::Span|super::Span::current\(\))">(.*?)</a>'
    )
    # rustdoc emits optional implementor scripts for public traits even when
    # none of the published crates implements them. Keep real scripts intact.
    optional = re.compile(
        r'<script src="((?:\.\./)+trait\.impl/llm_guard_core/scanner/'
        r'trait\.(?:Detector|ScoringStrategy)\.js)" async></script>'
    )
    for page in api.rglob("*.html"):
        html = page.read_text(encoding="utf-8")
        fixed = external.sub(r"\1", html)
        fixed = optional.sub(lambda m: m[0] if (page.parent / m[1]).exists() else "", fixed)
        if fixed != html:
            page.write_text(fixed, encoding="utf-8")


def build():
    if not (DIST / "scanner_bg.wasm").is_file():
        raise SystemExit("Build Pages before staging documentation.")
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as tmp:
        work = Path(tmp)
        docs = work / "docs"
        copy(ROOT / "site/llm-guard.svg", docs / "llm-guard.svg")
        copy(ROOT / "scripts/zensical.toml", work / "zensical.toml")
        for source, dest in PAGES.items():
            stage(source, dest, docs)
        subprocess.run(["zensical", "build", "--clean", "--strict"], cwd=work, check=True)
        for src, dest in [(work / "site", DIST / "docs"), (ROOT / "target/api/doc", DIST / "api")]:
            if dest.exists():
                shutil.rmtree(dest)
            shutil.copytree(src, dest)
        finish_rustdoc(DIST / "api")
        copy(ROOT / "site/api.html", DIST / "api/index.html")


if __name__ == "__main__":
    build()
