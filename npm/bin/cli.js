#!/usr/bin/env node
// Thin launcher: hands stdio straight to the Rust server so the MCP host talks
// to the real binary, not to a Node proxy that would have to reformat frames.

const { spawn } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

const bundled = path.join(__dirname, "..", "vendor", "uia-snapshot-mcp.exe");
const binary = fs.existsSync(bundled) ? bundled : "uia-snapshot-mcp";

const child = spawn(binary, process.argv.slice(2), {
  stdio: "inherit",
  windowsHide: true,
});

child.on("error", (error) => {
  console.error(`uia-snapshot-mcp: cannot start ${binary}: ${error.message}`);
  console.error("Install the binary with: cargo install uia-snapshot-mcp");
  process.exit(1);
});

child.on("exit", (code, signal) => {
  if (signal) {
    process.kill(process.pid, signal);
    return;
  }
  process.exit(code ?? 0);
});
