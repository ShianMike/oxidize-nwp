# Security policy

## Report a vulnerability privately

**Keep suspected vulnerabilities out of public issues, discussions and pull requests.** The public contribution process starts only after maintainers agree that the necessary details can be shared safely.

1. On the repository's **Security** tab, choose **Report a vulnerability** if the option is available. Follow [GitHub's private reporting instructions](https://docs.github.com/en/code-security/security-advisories/guidance-on-reporting-and-writing-information-about-vulnerabilities/privately-reporting-a-security-vulnerability).
2. If that option is unavailable and you have no private contact, open an issue titled **Private contact request** with only the sentence “Please arrange a private way for me to contact a maintainer.” Wait for a private channel before sharing details.
3. Keep communication about the vulnerability in that channel. Coordinate any public write-up and the timing of a fix with the maintainers.

## What to send privately

- The affected component, version or commit, operating system and relevant feature flags. Include `oxinwp --version` for the CLI or the Python and package versions for the bindings.
- What you expected, what occurred, who could be affected and any conditions needed to reproduce it.
- Minimal steps using a local fixture or a service you control. Include a small synthetic input if it helps. Describe large or potentially harmful inputs before sharing them.
- A workaround or proposed fix if you have one, and whether you would like public credit.

Remove tokens, cookies, signed URL parameters, private hostnames, personal file paths and confidential weather data. Do not test against third-party providers or other people's systems without permission.

## Scope and fixes

Reports can cover the Rust library, `oxinwp`, Python bindings, the local HTTP service, data parsers, downloads, caches, builds and release artifacts. Examples include a crafted file causing resource exhaustion, a download writing outside its intended destination or a log exposing credentials.

Maintainers evaluate reports against the latest release and the default branch. Reports about older versions are welcome. There is no guaranteed backport schedule. Maintainers will assess the impact, request more information if needed and coordinate remediation and disclosure with the reporter.

A missing forecast cycle, a changed provider path or a decoding discrepancy with no security impact belongs in a [regular issue](CONTRIBUTING.md#start-with-an-issue). When in doubt, report privately first.
