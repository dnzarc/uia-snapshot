# Contributing

Thanks for looking. This crate exists so that desktop agents stop re-writing
the same UIA plumbing, which only works if the plumbing is easy to change.

## Setup

```powershell
rustup component add rustfmt clippy
cargo test --all
cargo fmt --all
cargo clippy --all-targets -- -D warnings
```

CI runs the same four commands on `windows-latest`.

## Trying it against a real app

```powershell
cargo install --path crates/uia-snapshot-cli
uia-snap --list
uia-snap --title Notepad
```

For an end-to-end round trip (select a tab, type, read it back):

```powershell
$f = "$env:TEMP\uia-snapshot-test.txt"
Set-Content -Path $f -Value "" -NoNewline
Start-Process notepad -ArgumentList $f
cargo run -p uia-snapshot --example interact
```

## Ground rules

- **Pruning changes are a feature, not a cleanup.** If you change what gets
  dropped, add a snapshot of a real app showing the before and after in the PR.
- **No new dependencies** without a reason in the description. The crate builds
  in seconds and should stay that way.
- **Every new rule needs a test.** Rendering and pruning are pure functions;
  test them without a desktop.
- **Keep `unsafe` blocks tiny and commented** with the UIA call they wrap.

## Good first issues

| Task | Where |
|---|---|
| Add `Disabled`/`Focused` flags to rendered output | `snapshot.rs` |
| Add per-node `IsKeyboardFocusable` | `session.rs` |
| Support `--title` matching by regex | `uia-snapshot-cli` |
| Pretty-print JSON with `--json --compact` variant | `uia-snapshot-cli` |
| Collapse repeated sibling `Text` nodes into one line | `session.rs` |
| Add a `Session::path(id)` helper returning the ancestor chain | `session.rs` |

Open an issue first if you are unsure about the shape; small PRs get reviewed
faster than large ones.
