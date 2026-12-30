# Threat model for the v1.0 design

Read [current data handling](SECURITY.md) for v0.10.0 behavior. The controls below are acceptance requirements. The scanner helps a caller inspect evidence. It cannot grant permissions, sanitize arbitrary text or guarantee detection.

## Assets and boundaries

Protect original prompt text, local revisions and excerpts, credentials, integrity of effective rules and scores, confirmed request contents, available resources and signed artifacts. A local user chooses the trust policy. A prompt author, a project directory, an imported pack and an external model cannot grant themselves trust.

| Boundary | Failure to prevent | Required control and verification |
| --- | --- | --- |
| Input → scanner | Oversized, malformed or dense input exhausts resources | Bounded streaming UTF-8 reads on every snapshot, checked arithmetic and bounded evidence. Exercise invalid bytes, Unicode and dense reports. |
| Pack → compiler | Excessive compilation or hidden policy replacement | Validate schema, composition and budgets before accepting packs. Reject conflicts and record effective identity. |
| Directory → configuration | Unselected profiles redirect prompts or credentials | No implicit project discovery. Require explicit trusted files, fail on missing selections, reserve noop case-insensitively and test zero requests with local counters. |
| Credential store → client | Secrets appear in files, logs or previews | Resolve only the chosen environment or Keychain reference. Redact debug output, errors and headers. Test fake secrets and inspect all outputs. |
| Local results → destination | Too much information leaves the device | Mask before slicing, preserve offsets, separate report and provider settings. Check the exact serialized body, including excluded metadata, after edits. Confirm Inspector sends and test cancellation. |
| Client → transport | Endpoint substitution, replay or runaway responses | Validate the actual destination, disallow redirects, bind credentials to it, bound response reads even without Content-Length and verify retry counts. |
| Provider → caller | Model text changes local decisions or spoofs output | Validate schema and size, escape controls and render text safely. Test malformed, empty and oversized replies and independence of heuristic results. |
| Build → release | Unexpected dependencies or artifact substitution | Inspect both lockfiles, license and advisory exceptions, verify package contents, signatures and digests, record SBOM and provenance where available. |

## Defaults and failure handling

- Local scan, validation, preview and cancellation perform no network operations. No telemetry, crash uploads, automatic profile or rule discovery over the network. The browser downloads site assets separately from prompt processing.
- Require HTTPS for remote destinations. Permit HTTP on loopback. Private-network HTTP requires an explicit exception. Reject public HTTP, embedded credentials, query strings and fragments in base URLs. Apply destination policy consistently after resolving names. A network location alone cannot establish trust.
- Limit provider excerpts to 800 masked characters and eight finding summaries by default. Allow fewer or no summaries. Enforce a 1 MiB response limit while reading. Default timeout is 30 seconds per attempt with a maximum of two retries. Use zero automatic retries for agent gateways by default, including absent and blank settings. Never replay a rejected credential.
- Only a fully evaluated prompt gets an authoritative local score. Truncated display preserves counts. An optional provider failure leaves the local result available. A required verdict failure returns a failed operation with the local result identified separately.

## Residual risk and response

Masking can miss unfamiliar secret formats and reveal byte lengths. Local endpoints can forward content. Prompt and rule coverage is finite. Treat every export and verdict as sensitive. Keep independent authorization controls outside the scanner.

Review this model whenever data flows or trust boundaries change. For a suspected defect, preserve only sanitized reproductions, use a verified private reporting channel, identify affected versions, contain disclosure, add regression tests and coordinate a fix and advisory. Establish and verify the private contact and supported-version policy before release. Avoid publishing sensitive reports or inventing an unverified contact.
