use image_generator::cli::{Cli, Mode};
use image_generator::startup;

fn main() {
    let cli = Cli::parse();
    let mode = cli.selected_mode();

    // No arguments: print help and exit successfully (per FR-CLI-001).
    if matches!(mode, Mode::Help) {
        let mut cmd = <Cli as clap::CommandFactory>::command();
        cmd.print_help().expect("failed to print help");
        println!();
        return;
    }

    let rt = tokio::runtime::Runtime::new().expect("failed to build tokio runtime");
    if let Err(e) = rt.block_on(startup::run(mode)) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}
