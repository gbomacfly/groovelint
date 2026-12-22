use clap::Parser;

/// A linter for your music library.
///
/// This is the project skeleton. `scan` and `check` arrive with v0.1,
/// see docs/ROADMAP.de.md.
#[derive(Parser)]
#[command(version, arg_required_else_help = true)]
struct Cli {}

fn main() {
    Cli::parse();
}
