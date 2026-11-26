//! `uia-snapshot-mcp`: a Model Context Protocol server over `uia-snapshot`.
//!
//! Speaks JSON-RPC 2.0 on stdin/stdout. Diagnostics go to stderr so they never
//! corrupt the transport.

mod protocol;
mod server;
mod tools;

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments
        .iter()
        .any(|arg| arg == "--version" || arg == "-V")
    {
        println!("uia-snapshot-mcp {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if arguments.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "uia-snapshot-mcp {}\n\
             Model Context Protocol server over UI Automation. Windows only.\n\n\
             Reads newline-delimited JSON-RPC on stdin and writes responses on stdout.\n\
             Diagnostics go to stderr. There are no command line options: configure it\n\
             from your MCP host.",
            env!("CARGO_PKG_VERSION")
        );
        return;
    }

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
