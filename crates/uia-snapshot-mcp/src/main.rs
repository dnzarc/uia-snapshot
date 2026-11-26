//! `uia-snapshot-mcp`: a Model Context Protocol server over `uia-snapshot`.
//!
//! Speaks JSON-RPC 2.0 on stdin/stdout. Diagnostics go to stderr so they never
//! corrupt the transport.

mod protocol;
mod server;
mod tools;

fn main() {
    let mut server = match server::Server::new() {
        Ok(server) => server,
        Err(error) => {
            eprintln!("uia-snapshot-mcp: cannot start UI Automation: {error}");
            std::process::exit(1);
        }
    };

    if let Err(error) = server.serve() {
        eprintln!("uia-snapshot-mcp: {error}");
        std::process::exit(1);
    }
}
