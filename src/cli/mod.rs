//! CLI 命令定义与执行分发。

pub mod render;
mod commands;

use std::path::PathBuf;

use clap::{Parser, Subcommand};

use crate::cli::render::OutputMode;

/// 命令行参数。
#[derive(Parser)]
#[command(name = "tms", version, about = "Tomcat 应用启动编排器")]
pub struct Cli {
    /// 配置文件路径
    #[arg(short, long, global = true)]
    pub config: Option<PathBuf>,
    /// 以 JSON 输出
    #[arg(long, global = true)]
    pub json: bool,
    /// 纯文本输出
    #[arg(long, global = true)]
    pub plain: bool,
    /// 跳过确认提示
    #[arg(short = 'y', long, global = true)]
    pub yes: bool,
    /// 详细日志
    #[arg(short, long, global = true)]
    pub verbose: bool,
    /// 静默模式
    #[arg(short, long, global = true)]
    pub quiet: bool,
    /// 禁用颜色
    #[arg(long, global = true)]
    pub no_color: bool,
    /// 子命令
    #[command(subcommand)]
    pub command: Option<Command>,
}

/// 顶层子命令。
#[derive(Subcommand)]
pub enum Command {
    /// 引导式初始化配置
    Init,
    /// 配置管理
    Config {
        /// 配置操作
        #[command(subcommand)]
        action: ConfigCommand,
    },
    /// 项目管理
    Project {
        /// 项目操作
        #[command(subcommand)]
        action: ProjectCommand,
    },
    /// JDK 管理
    Jdk {
        /// JDK 操作
        #[command(subcommand)]
        action: JdkCommand,
    },
    /// Tomcat 管理
    Tomcat {
        /// Tomcat 操作
        #[command(subcommand)]
        action: TomcatCommand,
    },
    /// 停止运行实例
    Stop {
        /// 项目名称
        project: Option<String>,
    },
    /// 查看运行实例状态
    Status,
    /// 查看日志
    Logs {
        /// 项目名称
        project: Option<String>,
        /// 实时跟随
        #[arg(short, long)]
        follow: bool,
        /// 只输出最后 N 行
        #[arg(short = 'n', long = "lines", value_name = "N", value_parser = clap::builder::RangedU64ValueParser::<usize>::new().range(1..))]
        lines: Option<usize>,
    },
    /// 清理缓存目录
    Clean {
        /// 项目名称，省略则清理全部
        project: Option<String>,
        /// 清理全部缓存
        #[arg(short, long)]
        all: bool,
        /// 只预览不清理
        #[arg(long)]
        dry_run: bool,
    },
    /// 环境诊断
    Doctor,
    /// 生成 shell 补全脚本
    Completion {
        /// shell 类型
        shell: clap_complete::Shell,
    },
    /// 启动项目
    Run {
        /// 项目名称
        project: Option<String>,
        /// 部署全部子项
        #[arg(short, long)]
        all: bool,
        /// 部署指定子项，可重复
        #[arg(short, long)]
        item: Vec<String>,
        /// 启用 JPDA 调试
        #[arg(short, long)]
        debug: bool,
        /// 后台运行
        #[arg(short, long)]
        background: bool,
        /// 覆盖 HTTP 端口
        #[arg(long)]
        http_port: Option<u16>,
        /// 覆盖 Server 端口
        #[arg(long)]
        server_port: Option<u16>,
        /// 覆盖 JPDA 端口
        #[arg(long)]
        jpda_port: Option<u16>,
        /// 只预览计划，不落盘不启动
        #[arg(long)]
        dry_run: bool,
    },
}

/// 配置操作。
#[derive(Subcommand)]
pub enum ConfigCommand {
    /// 显示生效配置
    Show,
    /// 显示配置文件路径
    Path,
    /// 校验配置
    Validate,
    /// 输出示例配置
    Sample,
}

/// 项目操作。
#[derive(Subcommand)]
pub enum ProjectCommand {
    /// 列出项目
    #[command(visible_alias = "ls")]
    List,
    /// 添加项目
    Add {
        /// 项目名称
        name: String,
        /// 绑定的 JDK
        #[arg(long)]
        jdk: Option<String>,
        /// 绑定的 Tomcat
        #[arg(long)]
        tomcat: Option<String>,
        /// 覆盖 HTTP 端口
        #[arg(long)]
        http_port: Option<u16>,
        /// 覆盖 Server 端口
        #[arg(long)]
        server_port: Option<u16>,
        /// 覆盖 JPDA 端口
        #[arg(long)]
        jpda_port: Option<u16>,
    },
    /// 删除项目
    #[command(visible_alias = "rm")]
    Remove {
        /// 项目名称
        name: String,
    },
    /// 重命名项目
    Rename {
        /// 原项目名称
        old: String,
        /// 新项目名称
        new: String,
    },
    /// 显示项目详情
    Show {
        /// 项目名称
        name: String,
    },
    /// 打开项目配置文件
    Edit {
        /// 项目名称
        name: String,
    },
    /// 启用项目
    Enable {
        /// 项目名称
        name: String,
    },
    /// 禁用项目
    Disable {
        /// 项目名称
        name: String,
    },
    /// 子项管理
    Item {
        /// 子项操作
        #[command(subcommand)]
        action: ItemCommand,
    },
}

/// 子项操作。
#[derive(Subcommand)]
pub enum ItemCommand {
    /// 列出子项
    #[command(visible_alias = "ls")]
    List {
        /// 项目名称
        project: String,
    },
    /// 添加子项
    Add {
        /// 项目名称
        project: String,
        /// 子项名称
        name: String,
        /// 部署源路径
        #[arg(long)]
        doc_base: PathBuf,
        /// Context 路径
        #[arg(long)]
        context_path: Option<String>,
        /// 是否热部署
        #[arg(long)]
        reloadable: Option<bool>,
    },
    /// 删除子项
    #[command(visible_alias = "rm")]
    Remove {
        /// 项目名称
        project: String,
        /// 子项名称
        name: String,
    },
}

/// JDK 操作。
#[derive(Subcommand)]
pub enum JdkCommand {
    /// 列出已注册 JDK
    #[command(visible_alias = "ls")]
    List,
    /// 注册 JDK
    Add {
        /// 注册名称
        name: String,
        /// JAVA_HOME 路径
        path: PathBuf,
    },
    /// 删除 JDK
    #[command(visible_alias = "rm")]
    Remove {
        /// 注册名称
        name: String,
    },
    /// 设为全局默认
    Default {
        /// 注册名称
        name: String,
    },
    /// 显示 JDK 详情
    Info {
        /// 注册名称
        name: String,
    },
    /// 探测本机 JDK
    Detect,
    /// 绑定到项目
    Bind {
        /// 注册名称
        name: String,
        /// 项目名称
        #[arg(long)]
        project: String,
    },
}

/// Tomcat 操作。
#[derive(Subcommand)]
pub enum TomcatCommand {
    /// 列出已注册 Tomcat
    #[command(visible_alias = "ls")]
    List,
    /// 注册 Tomcat
    Add {
        /// 注册名称
        name: String,
        /// CATALINA_HOME 路径
        path: PathBuf,
    },
    /// 删除 Tomcat
    #[command(visible_alias = "rm")]
    Remove {
        /// 注册名称
        name: String,
    },
    /// 设为全局默认
    Default {
        /// 注册名称
        name: String,
    },
    /// 显示 Tomcat 详情
    Info {
        /// 注册名称
        name: String,
    },
    /// 探测本机 Tomcat
    Detect,
    /// 查看端口占位
    Ports {
        /// 注册名称
        name: String,
    },
    /// 绑定到项目
    Bind {
        /// 注册名称
        name: String,
        /// 项目名称
        #[arg(long)]
        project: String,
    },
}

/// 执行解析后的命令。
pub fn execute(cli: Cli) -> i32 {
    render::set_color(!cli.no_color && !cli.plain && !cli.json);
    let mode = OutputMode::from_flags(cli.json, cli.plain);
    let Some(command) = cli.command else {
        commands::overview(mode);
        return 0;
    };
    commands::dispatch(command, mode, cli.config, cli.yes)
}
