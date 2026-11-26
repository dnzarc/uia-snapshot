# @dnzarc/uia-snapshot-mcp

`npx` wrapper around the [uia-snapshot](https://github.com/dnzarc/uia-snapshot)
Model Context Protocol server. The package bundles the Windows binary; nothing
is downloaded at install time and Rust is not required.

## Use

```powershell
npx -y @dnzarc/uia-snapshot-mcp
```

Register it with an MCP host:

```json
{
  "mcpServers": {
    "uia-snapshot": { "command": "npx", "args": ["-y", "@dnzarc/uia-snapshot-mcp"] }
  }
}
```

## Tools

`list_windows`, `snapshot_window`, `click`, `set_value`, `toggle`, `focus`.

Windows only. MIT.
