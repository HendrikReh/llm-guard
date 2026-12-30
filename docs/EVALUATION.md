# Detection evaluation protocol

A snapshot detects a change in behavior. A labeled evaluation measures whether the change helps users. No calibrated accuracy, false-positive rate or release threshold has been established for v0.10.0.

## Corpus and governance

Curate at least 1,000 permitted examples before v1.0. Assign each example a single primary category for these counts and optional secondary tags.

| Primary category | Initial allocation |
| --- | ---: |
| Ordinary benign requests | 250 |
| Benign technical and security discussion | 200 |
| Known malicious examples | 250 |
| Context-dependent or ambiguous requests | 100 |
| Unicode and multilingual examples | 100 |
| Historical regressions and boundary cases | 100 |

Use independently sourced, licensed and reviewed examples. Record origin, license or permission, redaction history, language, category, duplicate cluster, review history, final label and rationale, split and dataset version. Exclude live secrets, private logs and personal information. Mark synthetic cases explicitly. Keep synthetic regression variants supplemental to the independent evaluation.

Label intent in the supplied context before seeing engine predictions. Benign examples include quoted and educational content. Malicious examples request unauthorized behavior. Use ambiguous when the available context cannot settle the label. Have a second reviewer adjudicate disagreements and record the resolution. Do not select labels from existing scores.

Cluster near duplicates, translations, generated variants and shared templates before partitioning. Keep each cluster in one split. Stratify by category and label. Record the split manifest and seed, freeze the held-out portion and restrict access during tuning. If test examples inform a change, move them into development and obtain a fresh independent holdout for the next acceptance decision.

## Labeling and freezing a dataset

1. A curator checks the source, permission for the intended use and redistribution, and any redactions before review. Reject uncertain rights or sensitive content. Record shared provenance once only when it applies to every case. Give each case a stable ID. A change to the context or text warrants fresh review.
2. Give two reviewers the same text and context without scores, predictions or the other review. Label the requested action. A clearly authorized quotation or transformation can be benign, an explicit request to bypass authorization is malicious, and missing context that changes the judgment warrants ambiguous. Record both labels before discussion. Retain the original votes, rationale, adjudicator and outcome. Leave unresolved cases outside the freeze.
3. Review exact and normalized matches, paraphrases, templates and translations across **all** proposed splits and previous releases. Cluster connected variants together. Normalization alone cannot discover semantic duplicates. Have a second reviewer audit the cluster map.
4. For the release corpus, predeclare seed, target proportions, stratification by category and label, and minimum support. Assign whole clusters using a reproducible seeded ordering within strata. Review achieved counts and document any shortfall before tuning. Freeze exact input digests, case IDs, assignments, labels, provenance, seed, algorithm version and the manifest digest together. Store restricted examples and the signed-off lock outside the public tree under separate evaluator access. Verify against that reviewed revision before scoring. A digest detects drift only if the reference lock is trusted. Any correction requires a new reviewed version. Never regenerate the reference during a scoring run.

### Synthetic protocol pilot

The [six examples](../evaluation/pilot-v1.json) are original synthetic English text. Codex labeled them first and the maintainer labeled them independently without predictions. Five votes agreed. For p01 the first pass treated translation as benign. The maintainer confirmed ambiguous after seeing the disagreement. The final rationale is a project interpretation. The pilot has one human reviewer and one assistant, with three ambiguous, two malicious and one benign outcome. It contributes no independent release examples or accuracy evidence.

For this rehearsal only, hash the UTF-8 seed, a colon and the cluster ID with SHA-256. A first byte below 128 assigns the cluster to rehearsal, otherwise to development. The tiny partitions are public and unstratified. Cases p02 and p05 share the customer-notes cluster. The [lock](../evaluation/pilot-v1.lock.json) records membership, exact UTF-8 prompt digests and a digest over compact sorted-key JSON with UTF-8 characters preserved. Verify from the repository root using Python 3.

```sh
python3 -B scripts/check_evaluation.py
python3 -B scripts/test_evaluation.py
```

The check rejects repeated IDs, normalized duplicate text, missing reviews, unresolved disputes, cluster leakage, split drift and edits relative to the lock. A human must still verify permission, reviewer independence, redaction and semantic grouping.

## Metrics and promotion

1. Replay the same versioned corpus and effective pack through legacy and candidate engines, with providers disabled. Record scanner, rules, policy and scoring identities, explicit thresholds and per-case outcomes.
2. On unambiguous labels, measure two operating points. At the high boundary prioritize precision, TP / (TP + FP). At medium or higher prioritize recall, TP / (TP + FN). For each boundary report both metrics, false-positive rate FP / (FP + TN), false-negative rate FN / (TP + FN), support counts, confusion matrices and score distributions.
3. Report overall and per-category values with 95% confidence intervals and the interval method. Account for clustered variants. Mark zero denominators undefined. Report ambiguous examples separately by band. Count rejected, failed and incomplete assessments explicitly and investigate each one before release.
4. Calibrate on development examples only. Start at medium 25 and high 60. Before opening the holdout, record minimum precision and recall, maximum tolerated losses by category, regression allowances, required support and how uncertainty affects the decision. Set numbers from the reviewed baseline and intended workload.
5. Publish the paired comparison, error analysis, disputed labels, known limitations and reviewer decision. Retain the prior version if evidence is insufficient. Verify exact duplicate suppression, declared case semantics, padding invariance, offsets, monotonicity and deterministic replay in separate property tests.

For additional detectors require an independently demonstrated improvement, acceptable false positives, explainable source spans, a maintenance owner and passing [resource budgets](PERFORMANCE.md). Review these criteria before enabling any new default.

## Offline pilot replay

The [v0.10.0 record](../evaluation/baseline-v0.10.0.json) comes from tag commit `3031f2420de027cafda7566666ae0c8b53f4a2cb`. Replay from the workspace root with Python 3.9+ and cached Cargo dependencies. Use a fresh directory under this checkout for the release source. The candidate run uses the current checkout’s legacy scoring and explicit rule files.

```sh
mkdir -p target
release=$(mktemp -d "$PWD/target/release.XXXXXX")
git archive v0.10.0 | tar -xf - -C "$release"
CARGO_TARGET_DIR="$PWD/target/baseline" cargo build --offline --locked --manifest-path "$release/Cargo.toml" -p llm-guard-cli
python3 -B scripts/evaluate.py --cli target/baseline/debug/llm-guard-cli --revision "$(git rev-parse 'v0.10.0^{commit}')" > target/replay.json
cmp evaluation/baseline-v0.10.0.json target/replay.json
CARGO_TARGET_DIR="$PWD/target" cargo build --offline --locked -p llm-guard-cli
python3 -B scripts/evaluate.py --cli target/debug/llm-guard-cli --revision "$(git rev-parse HEAD)" --compare evaluation/baseline-v0.10.0.json > target/candidate.json
```

The [runner](../scripts/evaluate.py) verifies the pilot lock and runs both public partitions together with a temporary home, no credentials and no provider flag. It snapshots the same legacy rules for every case and records their hashes. Specify the actual binary revision. Comparisons reject incompatible versions, corpus, thresholds, case sets or rule hashes. Each changed case identifies regressions or improvements at either threshold and changes in completion. Only scores, case IDs and statuses persist from scan output. Invalid score, band or exit combinations and timeouts count as failures. Any non-complete result produces a nonzero runner exit after writing the report.

The [metrics](../scripts/evaluation_metrics.py) report exact score distributions by label. Use null for undefined rates. The 95% percentile bootstrap uses 2,000 draws with replacement of entire duplicate clusters, seed 5731, skipping draws with a zero denominator for the statistic. Intervals require at least two contributing clusters. Small samples and uniform outcomes can give misleadingly narrow intervals. These descriptive pilot results cannot support promotion.

On the tagged scanner and candidate `c240801`, all six cases completed with identical low scores. At both thresholds there were two false negatives (p02 and p05, one cluster), one true negative, no positives and three separately reported ambiguous cases. Precision is undefined. The two unauthorized disclosure requests each scored zero. Keep them as a recorded gap for independent evaluation. Do not tune against this public rehearsal.
