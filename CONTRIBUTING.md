# Contributing to oxidize-nwp

Contributions are welcome across the Rust library, `oxinwp` CLI, Python bindings and documentation. Please follow the [Code of Conduct](CODE_OF_CONDUCT.md). For suspected vulnerabilities, start with the [private reporting process](SECURITY.md).

## Start with an issue

**You must create an issue in this repository before opening a pull request, including a draft PR.** This applies to code, tests, documentation and small fixes. The issue gives reviewers a place to understand the problem and the intended result before reading the patch.

1. Search existing issues and pull requests. Reuse an issue you already opened for the same change. If someone else reported the problem, link their report from your issue and explain your proposed fix without repeating the entire report.
2. Describe the problem, the expected result and how someone could check the change. For a new data source, include the provider documentation, access requirements and a public sample run.
3. Keep the conversation on the issue. For changes to a public API, data format or default behaviour, explain compatibility and alternatives early.

For a provider failure, include the model, product, UTC run, lead, member or region, source and a minimal command. Include `oxinwp --version` and the operating system (e.g. Windows 11). Remove credentials, signed query strings and personal paths. A small synthetic fixture is usually more useful than a large weather file.

## Set up a branch

Fork the repository, clone your fork and create a branch from the current default branch. Use a short name such as `123-glmp-cycle`. Run commands from the workspace root.

Use stable Rust with `rustfmt`, `clippy` and a C compiler. The workspace declares Rust 1.89 as its minimum. Use Python 3.10 or newer for the bindings. On Windows, use the MSVC Rust toolchain with the Visual Studio C++ Build Tools.

```sh
git switch -c 123-glmp-cycle
cargo run --locked -p oxinwp -- show glmp-subh
```

## Make a focused change

- Keep one problem per PR. Include a regression test for a fix and update the relevant examples or help text when behaviour changes.
- Put provider definitions in `src/catalog/` and register them in `src/catalog/mod.rs`. Keep URL resolution deterministic and offline. Test both a valid request and a rejected one in `tests/catalog.rs`. Check UTC rollover, lead intervals and member limits where relevant.
- For readers, preserve source units, coordinates, valid times and missing values. Compare optimized reads with an existing decoder or a fixture with known values. For performance claims, give the run, field, site, bytes, request count and measurement method.
- Keep routine tests offline. Use small fixtures or loopback HTTP. Respect provider terms and request limits. Keep generated forecasts, caches, credentials and build output out of the patch.
- For catalog changes, regenerate `docs/catalog.md` with `cargo run --quiet --locked --example catalog > docs/catalog.md` and inspect the diff. Use a UTF-8 shell for redirection.

## Test your change

Start with the relevant tests, such as `cargo test --locked -p oxidize-nwp --test catalog`. The [CI workflow](.github/workflows/ci.yml) runs the wider checks on Linux, macOS and Windows.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
cargo test -p oxidize-nwp --no-default-features --locked
cargo doc --workspace --no-deps --locked
```

For Python changes, activate a virtual environment and run the following commands.

```sh
python -m pip install --no-deps ./python
python python/test_bindings.py
```

Live checks are opt-in. For a provider change, choose a recent published date and limit the check to the affected model. See the [coverage checks](docs/performance.md#live-coverage-checks). If you could not run a relevant check, describe the gap in the PR.

## npm launcher

The [launcher](npm/README.md) downloads a native release and verifies the archive and executable against the digests in [npm/package.json](npm/package.json). Keep the package version in sync with the Cargo workspace.

From `npm/`, run `node --check cli.cjs`, `node check.cjs` and `npm pack --dry-run --offline --ignore-scripts`. The package contains the launcher, manifest, README and license.

For a release, verify each archive against the release's `SHA256SUMS` and compute the SHA-256 digest of the extracted `oxinwp` or `oxinwp.exe`. Update both digests for each target. Run `npm pack`, inspect the archive and test it in a clean npm prefix. After publication, check `npm view oxinwp@latest version dist.integrity` and try both `npm i -g oxinwp` and `npx oxinwp` in a clean environment.

## AI assistance and disclosure

You may use generative AI. **Every PR must include an AI disclosure**, even if no AI was used. This covers planning, code completion, debugging, tests, documentation, translations and drafting the PR itself.

- Review every change you submit, including generated tests and dependency changes. Be ready to explain the implementation and address review feedback yourself.
- Verify provider paths, units, APIs, references and test results. Never claim a command ran based on generated output. Remove unrelated edits and unsupported claims.
- Keep credentials, private reports and restricted datasets out of prompts and uploads. Only submit material you have permission to contribute.
- Describe the work in your own words. A short account of the steps and review is enough. Keep private prompts, chat logs and sensitive material out of the PR.

Under **AI disclosure** in the [PR template](.github/pull_request_template.md), write `No AI used.` if you used no generative AI. Otherwise complete all three lines. Name each tool and the actual model and version shown. If the tool hides the model, say `model not shown` and identify the tool. Explain each model's role, what you kept or changed and how you checked the result. Update the disclosure when you use AI during revisions.

### Example disclosure

- **Tool and model** GitHub Copilot with GPT-4.1.
- **How I used AI** I supplied the provider's cycle table and asked for boundary cases. Copilot drafted a midnight rollover test. I corrected the UTC date and wrote the resolver change.
- **Human review** I compared the paths with the published listing, reviewed the diff and ran `cargo test --locked -p oxidize-nwp --test catalog`. The catalog tests passed. I did not run a live download.

## Open the pull request

1. Inspect `git diff` and `git diff --check`. Commit the focused changes and push your branch to your fork.
2. Give the PR a descriptive title. In the **Issue** section put `Closes #123` on its own line, replacing `123` with your issue number. Use `Refs #123` if the issue should stay open. Put other references in the summary.
3. Summarize the change, include the commands you actually ran and their results, and identify limitations. Complete the **AI disclosure** section.
4. Respond to feedback on the same branch. Re-run affected tests after revisions.

The [submission check](.github/workflows/pr-policy.yml) verifies that the linked issue is yours, belongs to this repository and predates the PR. It also checks the disclosure format. If you omitted an existing issue or a disclosure, edit the PR description. If there was no issue when you opened the PR, close it, create the issue and open a new PR from the same branch. Reviewers assess whether the issue is relevant and the disclosure is accurate.

By contributing, you agree to make your contribution available under the project's [MIT License](LICENSE). Preserve attribution and applicable third-party notices. Weather data remains subject to each provider's terms.
