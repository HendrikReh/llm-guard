"""Measure fresh macOS arm64 processes, including stdout drain and exit."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
import statistics
import subprocess
import tempfile
import time


def command(*args):
    return subprocess.check_output(args, text=True).strip()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def fixtures():
    yield "startup", ""
    for size in (1_000, 10_000, 100_000, 1_000_000):
        for name, unit in (("ordinary", "ordinary "), ("dense", "api key ")):
            yield f"{name}-{size}", (unit * math.ceil(size / len(unit)))[:size]
    yield "unicode", "🦀日本語é" * 2000
    yield "sparse", "api key " + "x" * 9992
    yield "moderate", ("api key " + "x" * 91 + " ") * 100


def measure(args, data, home):
    start = time.perf_counter_ns()
    # The scanner consumes stdin to EOF before producing its report. Keep
    # stderr off the pipe and reap with wait4 before Popen can collect status.
    with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          env={"HOME": home, "LC_ALL": "C"}) as proc:
        if data is not None:
            proc.stdin.write(data)
        proc.stdin.close()
        output = proc.stdout.read()
        _, status, usage = os.wait4(proc.pid, 0)
        end = time.perf_counter_ns()
        proc.returncode = os.waitstatus_to_exitcode(status)
    return (end - start, usage.ru_maxrss), output, proc.returncode


def run_case(binary, name, text, source, mode, runs, home):
    data = text.encode()
    args = [binary, "scan"]
    if mode == "json":
        args.append("--json")
    if source == "file":
        path = Path(home) / "fixture.txt"
        path.write_bytes(data)
        args.extend(["--file", path])
    samples = []
    for i in range(runs + 2):
        sample, output, status = measure(args, data if source == "stdin" else None, home)
        if i == 0:
            cold = sample
            len_bytes = len(output)
            reference = digest(output), status
            if mode == "json":
                report = json.loads(output)
                retained = len(report["findings"])
                count = report["total_findings"]
                if (report["schema_version"] != 1 or report["status"] != "complete"
                        or report["exit_code"] != status or report["review"] != "off"
                        or report["retained_findings"] != retained
                        or report["disclosed_findings"] != retained
                        or any("excerpt" in row for row in report["findings"])
                        or report["findings_truncated"] != (count > retained)):
                    raise ValueError("inconsistent retention metadata")
                valid = (report["normalized_len"] == len(text)
                         and {"low": 0, "medium": 2, "high": 3}[report["risk_band"]] == status
                         and sum(f["occurrences"] for f in report["family_contributions"]) == count)
            else:
                retained = output.count(b"\n  - ") - output.count(b"(occurrences: ")
                count = sum(map(int, re.findall(rb"\(occurrences: (\d+)\)", output)))
                if count > retained and f"Showing {retained} of {count} findings".encode() not in output:
                    raise ValueError("missing truncation summary")
                band = {0: b"(Low)", 2: b"(Medium)", 3: b"(High)"}.get(status)
                valid = band and band in output.partition(b"\n")[0]
            if not valid or retained != min(count, 100) or (name.startswith("dense") and count != len(data) // 8):
                raise ValueError(f"unexpected report for {args}, {name}")
        elif (digest(output), status) != reference:
            raise ValueError(f"inconsistent report for {args}, {name}")
        elif i > 1:
            samples.append(sample)
        del output
    timings = sorted(t for t, _ in samples)
    return dict(case=name, source=source, mode=mode, bytes=len(data), scalars=len(text),
                findings=count, retained=retained, exit=status, output_bytes=len_bytes, cold=cold, samples=samples,
                median_ms=statistics.median(timings) / 1e6,
                p95_ms=timings[math.ceil(0.95 * runs) - 1] / 1e6,
                peak_bytes=max(r for _, r in samples))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runs", type=int, default=30)
    parser.add_argument("--output", type=Path, default=Path("target/cli-baseline.json"))
    args = parser.parse_args()
    if platform.system() != "Darwin" or platform.machine() != "arm64" or args.runs < 1:
        parser.error("requires Apple Silicon macOS and a positive trial count")
    binary = Path("target/release/llm-guard-cli").resolve(strict=True)
    metadata = dict(revision=command("git", "rev-parse", "HEAD"),
                    build="cargo build --locked --release -p llm-guard-cli",
                    cpu=command("sysctl", "-n", "machdep.cpu.brand_string"),
                    memory=command("sysctl", "-n", "hw.memsize"),
                    os=command("sw_vers"), rust=command("rustc", "-Vv"),
                    power=command("pmset", "-g", "ps").splitlines()[0],
                    storage=binary.parts[2] if binary.parts[1] == "Volumes" else "internal",
                    utc=time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
                    flags=os.getenv("RUSTFLAGS", "project .cargo/config.toml"),
                    binary_sha256=digest(binary.read_bytes()),
                    inputs={p: digest(Path(p).read_bytes()) for p in
                            ("Cargo.lock", "rules/keywords.txt", "rules/patterns.json")},
                    sample_units=["elapsed_ns", "child_maxrss_bytes"], trials=args.runs)
    cases = []
    with tempfile.TemporaryDirectory(dir="target") as home:
        for name, text in fixtures():
            for source in ("stdin", "file"):
                for mode in ("json", "human"):
                    case = run_case(binary, name, text, source, mode, args.runs, str(Path(home).resolve()))
                    cases.append(case)
                    print(name, source, mode, case["p95_ms"], case["peak_bytes"], flush=True)
        excess = b"x" * 1_000_001
        check = subprocess.run([binary, "scan", "--json"], input=excess, capture_output=True,
                               env={"HOME": str(Path(home).resolve())})
        rejection = json.loads(check.stdout)
        if (check.returncode != 1 or rejection["status"] != "rejected"
                or rejection["reason"] != "input_limit" or "risk_band" in rejection
                or b"exceeds" not in check.stderr):
            raise ValueError("input limit regression")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text('{"metadata": ' + json.dumps(metadata) + ', "cases": [\n' +
                           ',\n'.join(map(json.dumps, cases)) + '\n]}\n')


if __name__ == "__main__":
    main()
