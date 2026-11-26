//! `uia-snap`: inspect and drive a window from the terminal.

use clap::{Parser, Subcommand};
use uia_snapshot::{Action, Session, SnapshotOptions, Target, View};

#[derive(Parser)]
#[command(
    name = "uia-snap",
    version,
    about = "Snapshot the Windows UI Automation tree as compact, LLM-friendly text",
    after_help = "Examples:\n  \
        uia-snap --title Notepad\n  \
        uia-snap --title Notepad click 5\n  \
        uia-snap --foreground --json --max 200\n  \
        uia-snap --list"
)]
struct Cli {
    /// Snapshot the foreground window. This is the default target.
    #[arg(long, conflicts_with_all = ["hwnd", "title", "pid"])]
    foreground: bool,

    /// Target a native window handle: decimal or 0x-prefixed hex.
    #[arg(long, value_parser = parse_hwnd, conflicts_with_all = ["title", "pid"])]
    hwnd: Option<isize>,

    /// Target the first window whose title contains this text.
    #[arg(long, conflicts_with = "pid")]
    title: Option<String>,

    /// Target the first window owned by this process id.
    #[arg(long)]
    pid: Option<u32>,

    /// Emit JSON instead of text.
    #[arg(long)]
    json: bool,

    /// Hard cap on node count.
    #[arg(long, default_value_t = 500)]
    max: usize,

    /// Maximum tree depth.
    #[arg(long, default_value_t = 12)]
    depth: u32,

    /// Keep off-screen and zero-sized leaves.
    #[arg(long)]
    all: bool,

    /// Walk the raw tree instead of the control view.
    #[arg(long)]
    raw: bool,

    /// Skip reading control values.
    #[arg(long)]
    no_values: bool,

    /// List top-level windows and exit.
    #[arg(long)]
    list: bool,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Press a node: invoke, else select, else the legacy default action.
    Click {
        /// Node id from this run's snapshot.
        id: u32,
    },
    /// Replace a node's text.
    SetValue {
        /// Node id from this run's snapshot.
        id: u32,
        /// Text to type into the control.
        text: String,
    },
    /// Select a node.
    Select {
        /// Node id from this run's snapshot.
        id: u32,
    },
    /// Toggle a checkbox or toggle button.
    Toggle {
        /// Node id from this run's snapshot.
        id: u32,
    },
    /// Move keyboard focus to a node.
    Focus {
        /// Node id from this run's snapshot.
        id: u32,
    },
}

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run() -> uia_snapshot::Result<()> {
    let cli = Cli::parse();

    if cli.list {
        for window in uia_snapshot::list_windows() {
            println!(
                "{:<18} pid={:<7} {:<28} {}",
                format!("0x{:X}", window.hwnd_value() as usize),
                window.pid,
                window.class,
                window.title
            );
        }
        return Ok(());
    }

    let target = if let Some(hwnd) = cli.hwnd {
        Target::Hwnd(hwnd)
    } else if let Some(title) = &cli.title {
        Target::TitleContains(title.clone())
    } else if let Some(pid) = cli.pid {
        Target::Pid(pid)
    } else {
        Target::Foreground
    };

    let options = SnapshotOptions {
        max_nodes: cli.max,
        max_depth: cli.depth,
        skip_offscreen: !cli.all,
        view: if cli.raw { View::Raw } else { View::Control },
        include_values: !cli.no_values,
    };

    let mut session = Session::new()?;
    let snapshot = session.snapshot(&target, &options)?;

    if cli.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&snapshot).unwrap_or_else(|_| "{}".into())
        );
    } else {
        print!("{}", snapshot.render());
    }

    if let Some(command) = cli.command {
        let (id, action) = match &command {
            Command::Click { id } => (*id, Action::Invoke),
            Command::SetValue { id, text } => (*id, Action::SetValue(text.clone())),
            Command::Select { id } => (*id, Action::Select),
            Command::Toggle { id } => (*id, Action::Toggle),
            Command::Focus { id } => (*id, Action::Focus),
        };
        session.act(id, &action)?;
        println!("\nok: {} on [{}]", action_name(&command), id);
    }

    Ok(())
}

fn action_name(command: &Command) -> &'static str {
    match command {
        Command::Click { .. } => "click",
        Command::SetValue { .. } => "set_value",
        Command::Select { .. } => "select",
        Command::Toggle { .. } => "toggle",
        Command::Focus { .. } => "focus",
    }
}

fn parse_hwnd(raw: &str) -> Result<isize, String> {
    let text = raw.trim();
    let parsed = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => isize::from_str_radix(hex, 16),
        None => text.parse::<isize>(),
    };
    parsed.map_err(|_| format!("invalid window handle: {raw}"))
}
