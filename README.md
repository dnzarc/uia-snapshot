# uia-snapshot

[![ci](https://github.com/dnzarc/uia-snapshot/actions/workflows/ci.yml/badge.svg)](https://github.com/dnzarc/uia-snapshot/actions/workflows/ci.yml)

Token-efficient, LLM-friendly snapshots of the Windows UI Automation tree.

Every desktop agent, RPA tool and accessibility script needs the same three
things from Windows UI Automation:

1. a pruned, token-cheap view of what is on screen,
2. stable handles it can act on,
3. a way to invoke those handles.

Everyone writes this layer from scratch, and everyone hits the same wall: UIA
hands you a 4000-node tree where half the nodes are anonymous layout panes, the
control type names are localized, the interesting elements do not expose
`InvokePattern`, and node handles are COM objects that do not survive a process
boundary.

`uia-snapshot` is that layer, packaged.

## What it is not

- Not a driver. It does not synthesize mouse or keyboard input (yet).
- Not a browser automation tool. It drives native windows.
- Not cross-platform. It is Windows-only by design.

## Install

Not published to crates.io yet. Until it is:

```powershell
git clone https://github.com/dnzarc/uia-snapshot
cd uia-snapshot
cargo install --path crates/uia-snapshot-cli   # gives you `uia-snap`
```

Or as a path/git dependency:

```toml
[dependencies]
uia-snapshot = { git = "https://github.com/dnzarc/uia-snapshot" }
```

## CLI

```powershell
uia-snap --list                      # top-level windows
uia-snap --foreground                # snapshot the focused window
uia-snap --title Notepad             # first window with that title
uia-snap --hwnd 0x00010A2C           # exact window
uia-snap --pid 14656                 # first window of a process
uia-snap --title Notepad --json      # machine-readable
uia-snap --title Notepad click 7     # snapshot, then press node 7
uia-snap --title Notepad set-value 3 "hello"
```

Real output for Notepad on Windows 11:

```text
# Window "uia-snapshot-test.txt, Not Defteri" (hwnd=0x5405B0, pid=20820, class=Notepad)
[1] Window "uia-snapshot-test.txt, Not Defteri" @878,1 676x785
  [2] Document "Metin düzenleyici" @884,76 664x672 actions=set_value
  [3] Tab @924,11 287x32 id="Tabs"
    [4] List @926,11 248x32 id="TabListView"
      [5] TabItem "uia-snapshot-test.txt. Değiştirilmedi." @928,11 246x32 actions=select
        [6] Text "uia-snapshot-test.txt" @941,19 115x15
        [7] Button "Sekmeyi Kapat" @1133,15 32x24 id="CloseButton" actions=invoke
```

Forty lines instead of four thousand, and every actionable node says what it
supports.

## MCP server

`uia-snapshot-mcp` exposes this crate as a [Model Context Protocol](https://modelcontextprotocol.io)
server, so an LLM host (Claude Desktop, Cursor, VS Code, OpenCode) can drive a
window through six tools: `list_windows`, `snapshot_window`, `click`,
`set_value`, `toggle`, `focus`.

```powershell
cargo install --path crates/uia-snapshot-mcp
# or, without Rust:
npx -y uia-snapshot-mcp
```

Register it with a host that launches stdio servers:

```json
{
  "mcpServers": {
    "uia-snapshot": { "command": "uia-snapshot-mcp" }
  }
}
```

It answers both the stateless `2026-07-28` revision (per-request `_meta`,
`server/discover`, `resultType`) and the older `initialize` handshake, so hosts
that have not migrated yet keep working.

## Library

```rust
use uia_snapshot::{Action, Session, SnapshotOptions, Target};

let mut session = Session::new()?;
let snapshot = session.snapshot(&Target::Foreground, &SnapshotOptions::default())?;
println!("{}", snapshot.render());

for node in snapshot.nodes.iter().filter(|n| n.role == "Button") {
    println!("{} {} {:?}", node.id, node.name, node.actions);
}

session.act(7, &Action::Invoke)?;
session.act(2, &Action::SetValue("hello".into()))?;
```

`Snapshot` also implements `Serialize` when you need structured output;
`serde_json::to_string(&snapshot)` gives you the same tree without the render
formatting.

## How ids work

Ids are assigned in depth-first order and scoped to the most recent snapshot.
They are cheap ordered handles, not persistent identifiers: take a snapshot,
act on ids, take the next snapshot. Acting on an id from an older snapshot
returns `Error::UnknownNode` instead of clicking the wrong thing.

Given an unchanged tree, the same element gets the same id, which makes a
snapshot/act round trip through a file or a subprocess viable.

## Pruning

The tree is aggressively reduced before you see it:

| Rule | Why |
|---|---|
| Control view by default | Raw view is 5-10x larger and mostly layout |
| Drop invisible or zero-sized leaves | The agent cannot act on them |
| Drop nameless `Pane`/`Group`/`Custom` leaves | No information, no action |
| Collapse a single-child nameless wrapper | Chrome and Electron stack five per control |
| `max_nodes` / `max_depth` budget | Hard ceiling on tokens and latency |

Set `view: View::Raw`, `skip_offscreen: false` or a higher `max_nodes` when a
snapshot looks incomplete. `--max` is a soft cap: the walk stops at the next
subtree boundary, so a snapshot can overshoot slightly.

## Known limitations

- **No timeout per element.** A hung app can block a snapshot. UIA has no
  per-call timeout; the fix is a worker thread plus `CoCancelCall`, tracked in
  [#1](https://github.com/dnzarc/uia-snapshot/issues/1).
- **No mouse fallback.** Elements without `InvokePattern`, `SelectionItemPattern`
  or a legacy default action return `Unsupported`.
- **No caching.** Every node costs several COM round trips; caching UIA property
  requests is the obvious next speed-up.
- **Not `Send`.** A `Session` is bound to the thread that created it.

## Roadmap

- [ ] Per-call timeout and hang recovery
- [ ] Mouse fallback at the rect center for stubborn controls
- [ ] `napi-rs` bindings (`@uia-snapshot/node`)
- [ ] `pyo3` bindings (`uia-snapshot` on PyPI)
- [x] `uia-snapshot-mcp`, a thin MCP server over this crate
- [ ] Property caching

## Built with this

- [dnzarc/cat](https://github.com/dnzarc/cat): a desktop cat that walks on the
  taskbar and answers questions about the window on screen, using
  `snapshot_window` through the MCP server.

## Contributing

Small, focused PRs are welcome. Start with
[good first issues](https://github.com/dnzarc/uia-snapshot/labels/good%20first%20issue),
or pick something from the roadmap. Run `cargo test` and
`cargo run -p uia-snapshot --example interact` before opening a PR.

## License

MIT
