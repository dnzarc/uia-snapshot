//! End-to-end smoke test against a live Notepad window.
//!
//! Opens nothing itself: point it at a Notepad window that already has a tab
//! named like the scratch file below, then watch it select the tab, type into
//! the document and read the text back.
//!
//! ```text
//! cargo run -p uia-snapshot --example interact
//! ```

use uia_snapshot::{Action, Session, SnapshotOptions, Target};

const SCRATCH: &str = "uia-snapshot-test";

fn main() -> uia_snapshot::Result<()> {
    let mut session = Session::new()?;
    let options = SnapshotOptions::default();
    let target = Target::TitleContains("Not Defteri".into());

    let before = session.snapshot(&target, &options)?;
    println!("{}", before.render());

    let Some(tab) = before
        .nodes
        .iter()
        .find(|node| node.role == "TabItem" && node.name.contains(SCRATCH))
    else {
        eprintln!("no Notepad tab named {SCRATCH}; open the scratch file first");
        std::process::exit(2);
    };

    session.act(tab.id, &Action::Select)?;
    println!("\nselected tab [{}] {}", tab.id, tab.name);

    // The tree changed when the tab switched, so ids from `before` are stale.
    let after = session.snapshot(&target, &options)?;
    let Some(document) = after.nodes.iter().find(|node| node.role == "Document") else {
        eprintln!("no Document node in the snapshot");
        std::process::exit(2);
    };

    session.act(document.id, &Action::SetValue("merhaba".into()))?;
    println!("typed into document [{}]", document.id);

    let verify = session.snapshot(&target, &options)?;
    let typed = verify
        .nodes
        .iter()
        .find(|node| node.role == "Document")
        .and_then(|node| node.value.clone());

    match typed {
        Some(value) if value.contains("merhaba") => {
            println!("verified: document now reads {value:?}");
            Ok(())
        }
        other => {
            eprintln!("verification failed, document value was {other:?}");
            std::process::exit(1);
        }
    }
}
