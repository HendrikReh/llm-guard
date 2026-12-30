"""Run annotated examples as argv against local binaries, never through a shell."""
import argparse
import json
from pathlib import Path
import re
import selectors
import shlex
import shutil
import signal
import subprocess
import tempfile
import time
import tomllib

ROOT = Path(__file__).resolve().parents[1]
REFERENCE = ROOT / "docs/CLI_REFERENCE.md"
BLOCK = re.compile(r"^<!-- check-cli: (source|release|both) ([023 ]+) -->\n\n```sh\n(.*?)^```$", re.M | re.S)
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
BINS = {"source": ROOT / "target/debug/llm-guard-cli", "release": ROOT / "target/docs-tag/debug/llm-guard-cli"}
FILES = {"examples/" + name for name in ("chat.txt", "prompt_safe.txt", "prompt_suspicious.txt",
                                           "prompt_malicious.txt", "settings-v1.toml", "bundled.manifest.json")}
FILES.add("rules/bundled.v1.json")
ALLOWED = FILES | set("""--version list-rules scan --json --tail --file --rules-dir ./rules
    --with-llm --provider noop health --dry-run --config config validate show
    pack-pin --pack-manifest --disclosure minimal masked""".split())


def check(ok, where):
    if not ok:
        raise ValueError(where)


def run(home, binary, args, expected=0, stdin=""):
    kw = dict(cwd=home, env={"HOME": str(home), "NO_COLOR": "1"}, text=True,
              stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if "--tail" in args:
        check("--json" in args and "--file" in args, "tail requires file and JSON")
        with subprocess.Popen([binary, *args], stdin=subprocess.DEVNULL, **kw) as proc:
            try:
                with selectors.DefaultSelector() as selector:
                    selector.register(proc.stdout, selectors.EVENT_READ)
                    check(selector.select(15), "missing initial snapshot")
                # The CLI registers Ctrl+C just after writing the first snapshot.
                time.sleep(0.15)
                proc.send_signal(signal.SIGINT)
                output, _ = proc.communicate(timeout=10)
                status = proc.returncode
            finally:
                if proc.poll() is None:
                    proc.kill()
    else:
        result = subprocess.run([binary, *args], input=stdin, timeout=15, **kw)
        output, status = result.stdout, result.returncode
    check(status == expected and output.strip(), f"{binary.parent.parent.name} {args} expected {expected}, got {status}")
    return output.strip()


def reference(home):
    parts = ["# Source CLI reference", f"Generated from workspace {VERSION} with `just refresh-cli-reference`."]
    for command in ("", "scan", "list-rules", "pack-pin", "health", "config", "config validate",
                    "config show", "config migrate"):
        help_text = run(home, BINS["source"], [*command.split(), "--help"])
        help_text = "\n".join(line.rstrip() for line in help_text.splitlines())
        parts.extend(["## " + (command or "Global options"), "```text\n" + help_text + "\n```"])
    return "\n\n".join(parts) + "\n"


def parse(line, home):
    args = shlex.split(line)
    stdin = ""
    if args[:2] == ["printf", "%s"] and args[3:4] == ["|"]:
        stdin, args = args[2], args[4:]
    check(args and args.pop(0) in ("llm-guard-cli", "./llm-guard-cli/llm-guard-cli"), "unexpected command")
    if len(args) >= 2 and args[-2] == "<":
        check(args[-1] in FILES, "unexpected stdin")
        stdin, args = (home / args[-1]).read_text(), args[:-2]
    check(args and set(args) <= ALLOWED, "unsupported command arguments")
    if "--with-llm" in args or "health" in args:
        check(args.count("--provider") == 1 and args[args.index("--provider") + 1:][:1] == ["noop"],
              "only noop allowed")
    return args, stdin


def snippets(home, path):
    doc = path.read_text()
    blocks = BLOCK.findall(doc)
    check(blocks and len(blocks) == doc.count("<!-- check-cli:"), f"missing or malformed block in {path}")
    count = 0
    for target, exits, body in blocks:
        lines = body.strip().splitlines()
        check(len(lines) == len(exits.split()), "missing expected exit")
        for line, status in zip(lines, exits.split()):
            args, stdin = parse(line, home)
            for key in (BINS if target == "both" else [target]):
                output = run(home, BINS[key], args, int(status), stdin)
                count += 1
                if "--json" in args or "pack-pin" in args or "show" in args:
                    value = json.loads(output)
                    if "scan" in args:
                        check(value["risk_band"] == {"0":"low", "2":"medium", "3":"high"}[status],
                              "band mismatch")
                        if key == "source":
                            check(value["schema_version"] == 1 and value["status"] == "complete"
                                  and value["exit_code"] == int(status), "unexpected scan contract")
                        if "minimal" in args:
                            check("findings" not in value and value["disclosed_findings"] == 0,
                                  "unexpected minimal details")
                        else:
                            check(isinstance(value["findings"], list), "report mismatch")
                            if key == "source":
                                check(all(("excerpt" in row) == ("masked" in args)
                                          for row in value["findings"]), "excerpt disclosure")
                    elif "pack-pin" in args:
                        pin = json.loads((home / "examples/bundled.manifest.json").read_text())["layers"][0]["pin"]
                        check(value == pin, "stale bundle pin")
                    elif "show" in args:
                        check(value["max_input_bytes"]["value"] == 1000000, "unexpected settings")
                    else:
                        check(isinstance(value, list) and value, "rule list empty")
                if path.name == "README.md" and stdin:
                    check("```text\n" + output + "\n```" in doc, "stale README report")
    return count


def fence(doc, language):
    matches = re.findall(r"^`{3}" + language + r"\n(.*?)^`{3}$", doc, re.S | re.M)
    check(len(matches) == 1, "expected one " + language + " example")
    return matches[0]


def examples(home):
    source = BINS["source"]
    usage = (ROOT / "docs/USAGE.md").read_text()
    (home / "limits.toml").write_text(fence(usage, "toml"))
    run(home, source, ["--config", "limits.toml", "config", "validate"])
    for content in [fence(usage, "yaml"), fence((ROOT / "docs/INSPECTOR.md").read_text(), "yaml"),
                    (ROOT / "llm_providers.example.yaml").read_text()]:
        (home / "sample.yaml").write_text(content)
        run(home, source, ["--providers-config", "sample.yaml", "config", "validate"])
    custom = home / "custom"
    custom.mkdir()
    doc = (ROOT / "docs/RULE_AUTHORING.md").read_text()
    (custom / "keywords.txt").write_text(fence(doc, "text"))
    (custom / "patterns.json").write_text(fence(doc, "json"))
    rows = json.loads(run(home, source, ["--rules-dir", "custom", "list-rules", "--json"]))
    check({row["id"] for row in rows} == {"INSTR_OVERRIDE", "CODE_SHELL"}, "authored rules changed")
    table = re.findall(r"\]\((examples/prompt_\w+\.txt)\) \| ([\d.]+) \| (\w+) \| (\d) \|",
                       (ROOT / "README.md").read_text())
    check(len(table) == 3, "missing score rows")
    for path, score, band, status in table:
        check(path in FILES, "unexpected fixture")
        for binary in BINS.values():
            report = json.loads(run(home, binary, ["scan", "--file", path, "--json"], int(status)))
            check((report["risk_score"], report["risk_band"]) == (float(score), band.lower()), "score drift")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--refresh", action="store_true")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        generated = reference(home)
        if args.refresh:
            REFERENCE.write_text(generated)
            return
        check(REFERENCE.read_text() == generated, "stale CLI help, run just refresh-cli-reference")
        tags = set(re.findall(r"/releases/tag/(v[0-9.]+)", (ROOT / "site/index.html").read_text()))
        check(tags == {"v0.10.0"}, "update the reviewed tag and matching example binary")
        for key, binary in BINS.items():
            version = VERSION if key == "source" else "0.10.0"
            check(run(home, binary, ["--version"]).split()[-1] == version, "CLI version mismatch")
        for path in FILES | {"rules/keywords.txt", "rules/patterns.json"}:
            (home / path).parent.mkdir(exist_ok=True)
            shutil.copyfile(ROOT / path, home / path)
        count = sum(snippets(home, ROOT / path) for path in
                    ("README.md", "docs/USAGE.md", "docs/RULE_AUTHORING.md"))
        check(count >= 33, "missing checked example block")
        examples(home)
        print(f"Verified {count} CLI runs, README scores, configuration, custom rules and generated help.")


if __name__ == "__main__":
    main()
