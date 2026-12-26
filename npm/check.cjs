// Verify the launcher metadata without downloading a release.
const assert = require("node:assert/strict");
const { execFileSync } = require("node:child_process");
const { readFileSync } = require("node:fs");
const manifest = require("./package.json");

const workspace = JSON.parse(execFileSync("cargo", [
  "metadata", "--no-deps", "--locked", "--format-version", "1",
], { cwd: __dirname, encoding: "utf8" }));
const cli = workspace.packages.find(pkg => pkg.name === "oxinwp");
assert.equal(manifest.name, cli.name);
assert.equal(manifest.version, cli.version);
assert.equal(manifest.repository.url, `git+${cli.repository}.git`);
assert.deepEqual(manifest.bin, { oxinwp: "cli.cjs" });
assert.equal(manifest.publishConfig.access, "public");
assert(!manifest.private && !manifest.dependencies && !manifest.scripts);
assert(readFileSync(require.resolve("./cli.cjs"), "utf8").startsWith("#!/usr/bin/env node\n"));
assert.deepEqual(Object.keys(manifest.artifacts).sort(), ["darwin-arm64", "linux-x64", "win32-x64"]);
for (const { archive, binary } of Object.values(manifest.artifacts)) {
  assert.match(archive, /^[a-f0-9]{64}$/);
  assert.match(binary, /^[a-f0-9]{64}$/);
}
