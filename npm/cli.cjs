#!/usr/bin/env node
"use strict";

const { execFileSync, spawnSync } = require("node:child_process");
const { createHash } = require("node:crypto");
const fs = require("node:fs");
const { homedir } = require("node:os");
const { join } = require("node:path");
const { artifacts, version } = require("./package.json");

const windows = process.platform === "win32";
const name = windows ? "oxinwp.exe" : "oxinwp";
const platform = process.platform + "-" + process.arch;
const repository = "https://github.com/ShianMike/oxidize-nwp";
const release = repository + "/releases/download/v" + version + "/";

function sha256(bytes) {
  return createHash("sha256").update(bytes).digest("hex");
}

function cacheRoot() {
  if (windows) return process.env.LOCALAPPDATA || join(homedir(), "AppData", "Local");
  if (process.platform === "darwin") return join(homedir(), "Library", "Caches");
  return process.env.XDG_CACHE_HOME || join(homedir(), ".cache");
}

async function download(artifact, directory, destination) {
  const file = "oxinwp-v" + version + "-" + artifact.suffix;
  const response = await fetch(release + file, { signal: AbortSignal.timeout(90000) });
  if (!response.ok) throw new Error("Cannot download " + file + " (HTTP " + response.status + ")");
  const bytes = Buffer.from(await response.arrayBuffer());
  if (sha256(bytes) !== artifact.archive) throw new Error("Checksum mismatch for " + file);

  // Windows tar needs a seekable ZIP. Only extract the verified executable.
  fs.mkdirSync(directory, { recursive: true, mode: 0o700 });
  const stage = fs.mkdtempSync(join(directory, "install-"));
  try {
    const archive = join(stage, file);
    const staged = join(stage, name);
    fs.writeFileSync(archive, bytes, { flag: "wx" });
    const tar = windows ? join(process.env.SystemRoot, "System32", "tar.exe") : "tar";
    execFileSync(tar, ["-xf", archive, "-C", stage, name]);
    if (sha256(fs.readFileSync(staged)) !== artifact.binary) throw new Error("Invalid executable");
    if (!windows) fs.chmodSync(staged, 0o755);
    if (!fs.existsSync(destination)) fs.renameSync(staged, destination);
  } finally {
    fs.rmSync(stage, { recursive: true });
  }
}

async function run() {
  const artifact = artifacts[platform];
  if (!artifact) throw new Error("No binary for " + platform + ". See " + repository + "#start-with-a-small-forecast");
  const directory = join(cacheRoot(), "oxinwp", version, platform);
  const binary = join(directory, name);
  if (!fs.existsSync(binary)) await download(artifact, directory, binary);
  if (sha256(fs.readFileSync(binary)) !== artifact.binary) {
    throw new Error("Cached binary failed verification. Remove " + binary + " and retry.");
  }
  // Running npx oxinwp without a subcommand is a request for usage.
  const args = process.argv.length > 2 ? process.argv.slice(2) : ["--help"];
  const result = spawnSync(binary, args, { stdio: "inherit" });
  if (result.error) throw result.error;
  process.exitCode = result.status ?? 1;
}

run().catch(error => {
  console.error("oxinwp: " + error.message);
  process.exitCode = 1;
});
