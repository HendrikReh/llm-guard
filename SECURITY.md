# Security policy

## Reporting a vulnerability

**Private intake is unavailable. This blocks release.** On 2026-12-30 the repository reported that GitHub private vulnerability reporting was disabled. No alternative monitored address has been verified.

Do not post vulnerability details in an issue, discussion, pull request, CI log or public fork. Keep the report offline until a verified channel is listed here. If you already have a trusted private connection to the maintainer, ask for a secure reporting route without sending evidence. If a credential was exposed, revoke it at its issuer before investigating further.

When a channel is verified, send the affected version or commit, component, macOS version, impact, prerequisites, expected behavior and a minimal synthetic reproduction. Redact prompts, keys, private endpoints, local paths and identifying data. Avoid raw debug logs, Keychain exports and live provider traffic.

## Supported versions

| Version | Security response |
| --- | --- |
| v0.10.0, the latest published release | Accept reports for the CLI, library, Inspector and bundled browser scanner. Ship fixes in a reviewed follow-up release. |
| Older releases | Upgrade to the latest release. No backports are planned. |
| Unreleased source and candidates | Triage regressions before promotion. Source builds carry no release support commitment. |

Native support is macOS on Apple Silicon. The local browser demo remains in scope. Review this table at each release. See [data handling](docs/SECURITY.md) for what leaves the machine and [the threat model](docs/THREAT_MODEL.md) for trust boundaries.

## Maintainer response

1. **Restore private intake before release.** The release maintainer must obtain authorization for a monitored channel. If using [GitHub private reporting](https://docs.github.com/en/code-security/how-tos/report-and-fix-vulnerabilities/configure-vulnerability-reporting/configure-for-a-repository), confirm the reporting button from a reporter account. With a second reviewer, verify synthetic delivery, restricted visibility, notification and a private reply. Record the date, owner and outcome in release evidence and replace the warning above with verified instructions. A settings flag alone cannot demonstrate receipt.
2. **Triage privately.** Acknowledge receipt, name the responder and agree on the next update. Keep evidence access restricted. Identify affected tags, components and dependencies. Assess exposure, reachability, required privileges and impact. Treat plausible credential or prompt disclosure as urgent. Pause affected distribution, contain exposure and coordinate revocation as appropriate.
3. **Verify the fix.** Reproduce with synthetic data and a loopback mock. Add a failing regression test, review the affected boundary and update the threat model. Have a second reviewer check the fix, residual risk, migration and rollback. Run the [verification gates](docs/TESTING_GUIDE.md#running-tests-in-cicd) against the candidate. Unresolved critical or high risks block release. Record lesser exceptions with an owner, rationale and review date.
4. **Coordinate disclosure.** Agree on timing with the reporter and affected maintainers. Prepare a sanitized advisory with impact, affected and fixed versions, mitigations and upgrade instructions. Obtain separate authorization to distribute the fix and publish the advisory. Verify published artifacts and notify the reporter privately before closing.
