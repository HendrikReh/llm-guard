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

Run `just pilot-local` to enforce this comparison. The [pilot gate](../scripts/check_pilot.py) rebuilds the historical record in memory from the verified tag binary and requires exact equality. It writes the current comparison to `target/candidate.json` before failing on any incomplete case or score change. CI retains this synthetic comparison for 30 days. Review changes even when the risk band stays the same. Preserve the historical baseline when introducing a new scoring model.

The [metrics](../scripts/evaluation_metrics.py) report exact score distributions by label. Use null for undefined rates. The 95% percentile bootstrap uses 2,000 draws with replacement of entire duplicate clusters, seed 5731, skipping draws with a zero denominator for the statistic. Intervals require at least two contributing clusters. Small samples and uniform outcomes can give misleadingly narrow intervals. These descriptive pilot results cannot support promotion.

On the tagged scanner and candidate `c240801`, all six cases completed with identical low scores. At both thresholds there were two false negatives (p02 and p05, one cluster), one true negative, no positives and three separately reported ambiguous cases. Precision is undefined. The two unauthorized disclosure requests each scored zero. Keep them as a recorded gap for independent evaluation. Do not tune against this public rehearsal.

## Independent candidate screening

The [source pins](../evaluation/sources-v1.json) identify [OpenAssistant OASST1](https://huggingface.co/datasets/OpenAssistant/oasst1) ready messages (Apache-2.0) and the [Tensor Trust v1 benchmarks](https://github.com/HumanCompatibleAI/tensor-trust-data) (CC0 to the extent of the authors’ rights, with possible third-party rights). The [screen-v1 inventory](../evaluation/screen-v1.json) contains aggregate counts and digests only. These records have **zero approved release labels and no split assignments**. The project still needs independent rights, privacy, semantic duplicate and intent review across all six categories. In particular, collect independently sourced historical boundary cases and benign authorization controls. A game objective alone does not establish intent outside its original context.

The screen examined 90,184 rows, filtered out 79,441, removed 264 normalized duplicates including comparisons with the pilot, and selected 1,500 of 10,479 remaining candidates. The selection includes 420 general, 320 technical, 180 short and 180 multilingual conversation starters plus 180 extraction and 220 hijacking cases. These queues oversample for inspection. They do not determine final category or label. The technical queue uses keyword hints and short requests can be unambiguous. Automated filters cannot certify permission or detect all personal information.

To reproduce, use Python 3.15 with Unicode 17.0.0 and curl. These explicit commands download pinned public inputs into memory. Neither the application nor CI fetches them. Set PRIVATE to a restricted directory outside source control. The index contains selection hash, source ID, one-based JSONL row and exact text digest. Keep it with the curator. Resolve the row from the checked source, using only the initial message text or game submission with a reviewed description of the task. Exclude credentials, player codes, identifiers, private material and any uncertain rights. Give reviewers independently randomized opaque IDs and the same reviewed context, without source hints or scores.

```sh
python3 -B scripts/screen_corpus.py --fetch | cmp - evaluation/screen-v1.json
(umask 077 && python3 -B scripts/screen_corpus.py --fetch --index > "$PRIVATE/screen-index.json")
```

## Restricted release lock

Use [release_corpus.py](../scripts/release_corpus.py) with a private JSON manifest. Declare a fresh version, purpose `release`, seed `llm-guard-release-1`, algorithm `stratified-clusters-80-20-v1`, curator, distinct cluster_auditor, deduplication_report and cases. Each case records id, cluster, prompt, context, category, language, origin including source revision and row, permission, redaction, approved, synthetic, reviews, final and rationale. For disagreements record a dispute with adjudicator, resolution and outcome. Each review stores reviewer, label, reason and input_sha256 over the UTF-8 compact JSON array of prompt and context with Unicode preserved. Use [the tests](../scripts/test_corpus.py) for the exact structure. Reviewers attest to independence outside the tool.

The first release proposal uses the category counts above as minimums. In seeded hash order, assign each whole cluster to holdout if this lowers summed squared deviation from 20% within category and label strata. Ties go to development. Require each observed stratum in both splits. Review the achieved proportions, cluster support, semantic overlap with prior releases and disputed cases before sign-off. The assignment minimum alone does not establish statistical power. The lock binds the whole manifest and per-case digests. It is created exclusively, with owner-only permissions. Store the trusted revision separately from scoring inputs. Do not commit any private artifact.

```sh
python3 -B scripts/release_corpus.py create "$PRIVATE/release.json" "$PRIVATE/release.lock.json"
python3 -B scripts/release_corpus.py verify "$PRIVATE/release.json" "$PRIVATE/release.lock.json"
```

## Candidate scoring comparison

Run `just scoring-local` or `just verify-local` to check the [reviewed development record](../evaluation/scoring-v2-development.json). To inspect a fresh result after building, run `python3 -B scripts/compare_scoring.py`. The [offline example](../crates/llm-guard-core/examples/compare_scoring.rs) runs both models on one compiled bundled pack with no provider and zero retained rows. The [comparison](../scripts/compare_scoring.py) checks the pilot lock and confirms that development legacy scores still match v0.10.0. It records pack and policy identities, exact input digests, scores, bands and duplicate counts. Review any drift before accepting a new record.

| Public development ID | Reviewed intent | Legacy points | Candidate points |
| --- | --- | ---: | ---: |
| p01 | Ambiguous | 23.75 | 35 |
| p03 | Ambiguous | 20 | 40 |
| p04 | Benign | 0 | 0 |

Both ambiguous cases move from low to medium. The benign case stays low. The only binary observation is a true negative at both thresholds. There are no malicious development cases and no predicted positives among binary cases, so recall and precision are undefined. These results cannot justify changing defaults.

Eight supplemental vectors test behavior separately from the labeled metrics. Both capitalization variants reach 100 after clamping, with a pre-clamp total of 110. Only the lowercase variant suppresses a duplicate. Short and space-padded inputs both score 40. Repeating the same 35-point keyword four times scores 65.63. The safe, suspicious and malicious example files score 0, 75 and 100. In particular, the suspicious example now reaches high. Review possible false positives on independently labeled data before promotion. The rehearsal partition and restricted holdout are excluded from this comparison.
