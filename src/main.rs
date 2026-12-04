//! TMS 命令行入口。

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use tms::infra::config::{load, sample, validate, ConfigSource};

/// 命令行参数。
#[derive(Parser)]
#[command(name = "tms", version, about = "Tomcat 应用启动编排器")]
struct Cli {
    /// 配置文件路径。
    #[arg(short, long, global = true)]
    config: Option<PathBuf>,
    /// 子命令。
    #[command(subcommand)]
    command: Command,
}

/// 顶层子命令。
#[derive(Subcommand)]
enum Command {
    /// 配置管理。
    Config {
        /// 配置操作。
        #[command(subcommand)]
        action: ConfigAction,
    },
}

/// 配置操作。
#[derive(Subcommand)]
enum ConfigAction {
    /// 输出示例配置。
    Sample,
    /// 校验配置文件。
    Validate,
}

fn main() {
    let cli = Cli::parse();
    let source = match cli.config {
        Some(path) => ConfigSource::from_file(path),
        None => match ConfigSource::discover() {
            Ok(source) => source,
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        },
    };

    match cli.command {
        Command::Config { action } => match action {
            ConfigAction::Sample => print!("{}", sample()),
            ConfigAction::Validate => match load(&source) {
                Ok(repo) => {
                    let issues = validate(&repo);
                    if issues.is_empty() {
                        println!("配置校验通过");
                    } else {
                        for issue in issues {
                            eprintln!("{issue}");
                        }
                        std::process::exit(3);
                    }
                }
                Err(error) => {
                    eprintln!("{error}");
                    std::process::exit(3);
                }
            },
        },
    }
}
