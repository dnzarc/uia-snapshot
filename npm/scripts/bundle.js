#!/usr/bin/env node
// Copies the release binary into ./vendor so `npm publish` ships a working
// package. Run manually with `npm run bundle`.

const { spawnSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

const repoRoot = path.resolve(__dirname, "..", "..");
const vendor = path.resolve(__dirname, "..", "vendor");
const source = path.join(repoRoot, "target", "release", "uia-snapshot-mcp.exe");

const build = spawnSync("cargo", ["build", "--release", "-p", "uia-snapshot-mcp"], {
  cwd: repoRoot,
  stdio: "inherit",
});

if (build.status !== 0) {
  console.error("cargo build failed; cannot bundle the binary");
  process.exit(build.status ?? 1);
}
if (!fs.existsSync(source)) {
  console.error(`missing release binary: ${source}`);
  process.exit(1);
}

fs.mkdirSync(vendor, { recursive: true });
const target = path.join(vendor, "uia-snapshot-mcp.exe");
fs.copyFileSync(source, target);
console.log(`bundled ${target}`);
