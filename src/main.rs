//! TMS 命令行入口。

use clap::Parser;
use tms::cli::{execute, Cli};

fn main() {
    let cli = Cli::parse();
    std::process::exit(execute(cli));
}
