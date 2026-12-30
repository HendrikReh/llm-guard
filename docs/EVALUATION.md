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

## Metrics and promotion

1. Replay the same versioned corpus and effective pack through legacy and candidate engines, with providers disabled. Record scanner, rules, policy and scoring identities, explicit thresholds and per-case outcomes.
2. On unambiguous labels, measure two operating points. At the high boundary prioritize precision, TP / (TP + FP). At medium or higher prioritize recall, TP / (TP + FN). For each boundary report both metrics, false-positive rate FP / (FP + TN), false-negative rate FN / (TP + FN), support counts, confusion matrices and score distributions.
3. Report overall and per-category values with 95% confidence intervals and the interval method. Account for clustered variants. Mark zero denominators undefined. Report ambiguous examples separately by band. Count rejected, failed and incomplete assessments explicitly and investigate each one before release.
4. Calibrate on development examples only. Start at medium 25 and high 60. Before opening the holdout, record minimum precision and recall, maximum tolerated losses by category, regression allowances, required support and how uncertainty affects the decision. Set numbers from the reviewed baseline and intended workload.
5. Publish the paired comparison, error analysis, disputed labels, known limitations and reviewer decision. Retain the prior version if evidence is insufficient. Verify exact duplicate suppression, declared case semantics, padding invariance, offsets, monotonicity and deterministic replay in separate property tests.

For additional detectors require an independently demonstrated improvement, acceptable false positives, explainable source spans, a maintenance owner and passing [resource budgets](PERFORMANCE.md). Review these criteria before enabling any new default.
