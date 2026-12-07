//! 命令执行逻辑。

use std::io::IsTerminal;
use std::path::PathBuf;

use inquire::{Confirm, MultiSelect, Select};

use crate::cli::render::{failure, render_one, render_rows, success, OutputMode, ProjectDetail};
use crate::infra::config::{
    load, save_global, save_projects, save_registry, ConfigRepo, ConfigSource, PortConfig,
};
use crate::usecase::{
    build_contexts, execute, resolve, to_view, RunRequest,
};
use crate::usecase::{
    add_item, add_jdk, add_project, add_tomcat, bind_jdk, bind_tomcat, config_path, config_sample,
    default_jdk, default_tomcat, detect_jdks_usecase, detect_tomcats_usecase, disable_project,
    edit_project, enable_project, jdk_info, list_items, list_jdks, list_projects, list_tomcats,
    remove_item, remove_jdk, remove_project, remove_tomcat, rename_project, show_config,
    show_project, validate_config, UsecaseError,
};

use super::{Command, ConfigCommand, ItemCommand, JdkCommand, ProjectCommand, TomcatCommand};

/// 显示环境概览。
pub fn overview(mode: OutputMode) {
    let source = match ConfigSource::discover() {
        Ok(source) => source,
        Err(error) => {
            eprintln!("{error}");
            return;
        }
    };
    let repo = match load(&source) {
        Ok(repo) => repo,
        Err(error) => {
            eprintln!("{error}");
            return;
        }
    };
    let cache = crate::infra::paths::cache_dir().ok();
    if mode == OutputMode::Json {
        let summary = serde_json::json!({
            "config": source.global,
            "cache": cache,
            "projects": repo.projects.len(),
            "jdks": repo.registry.jdk.len(),
            "tomcats": repo.registry.tomcat.len(),
        });
        println!("{}", serde_json::to_string_pretty(&summary).expect("概览应可序列化"));
        return;
    }
    println!("TMS {}", env!("CARGO_PKG_VERSION"));
    println!("配置:   {}", source.global.display());
    println!(
        "缓存:   {}",
        cache
            .map(|dir| dir.display().to_string())
            .unwrap_or_else(|| "未知".into())
    );
    println!("项目:   {} 个", repo.projects.len());
    println!("JDK:    {} 个注册", repo.registry.jdk.len());
    println!("Tomcat: {} 个注册", repo.registry.tomcat.len());
    println!();
    println!("提示: tms project list 查看项目 · tms config validate 校验配置");
}

/// 分发顶层命令。
pub fn dispatch(
    command: Command,
    mode: OutputMode,
    config: Option<PathBuf>,
    yes: bool,
) -> i32 {
    let source = match config {
        Some(path) => ConfigSource::from_file(path),
        None => match ConfigSource::discover() {
            Ok(source) => source,
            Err(error) => {
                eprintln!("{error}");
                return 1;
            }
        },
    };

    match command {
        Command::Init => init(&source, yes),
        Command::Config { action } => config_command(action, &source, mode),
        Command::Project { action } => project_command(action, &source, mode, yes),
        Command::Jdk { action } => jdk_command(action, &source, mode, yes),
        Command::Tomcat { action } => tomcat_command(action, &source, mode, yes),
        Command::Stop { project } => stop_command(project, yes),
        Command::Status => status_command(mode),
        Command::Logs {
            project,
            follow,
            lines,
        } => logs_command(project, follow, lines),
        Command::Clean {
            project,
            all,
            dry_run,
        } => clean_command(project, all, dry_run, mode, yes),
        Command::Doctor => doctor_command(&source, mode),
        Command::Completion { shell } => completion_command(shell),
        Command::Run {
            project,
            all,
            item,
            debug,
            background,
            http_port,
            server_port,
            jpda_port,
            dry_run,
        } => run_command(
            &source,
            project,
            all,
            item,
            debug,
            background,
            http_port,
            server_port,
            jpda_port,
            dry_run,
            mode,
        ),
    }
}

/// 停止运行实例。
fn stop_command(target: Option<String>, yes: bool) -> i32 {
    let Some(target) = target.or_else(|| {
        prompt_choice(
            "选择要停止的实例",
            crate::usecase::list_instances()
                .unwrap_or_default()
                .iter()
                .map(|instance| instance.id.clone())
                .collect(),
        )
    }) else {
        return report_missing_project();
    };
    if !yes
        && let Ok(instances) = crate::usecase::resolve_targets(&target)
        && instances.len() > 1
        && !confirm(&format!(
            "确认停止 {target} 的 {} 个实例？",
            instances.len()
        ))
    {
        return 0;
    }
    match crate::usecase::stop(&target) {
        Ok(()) => {
            println!("{}", success(&format!("已停止实例 {target}")));
            0
        }
        Err(error) => report(error),
    }
}

/// 查看运行实例状态。
fn status_command(mode: OutputMode) -> i32 {
    match crate::usecase::list_instances() {
        Ok(instances) => {
            render_rows(
                &instances,
                &["实例 ID", "项目", "PID", "子项", "HTTP", "状态"],
                mode,
            );
            0
        }
        Err(error) => report(error),
    }
}

/// 查看日志。
fn logs_command(target: Option<String>, follow: bool, lines: Option<usize>) -> i32 {
    let Some(target) = target.or_else(|| {
        prompt_choice(
            "选择实例",
            crate::usecase::list_instances()
                .unwrap_or_default()
                .iter()
                .map(|instance| instance.id.clone())
                .collect(),
        )
    }) else {
        return report_missing_project();
    };
    match crate::usecase::logs(&target, follow, lines) {
        Ok(()) => 0,
        Err(error) => report(error),
    }
}

/// 清理缓存目录。
fn clean_command(
    project: Option<String>,
    all: bool,
    dry_run: bool,
    mode: OutputMode,
    yes: bool,
) -> i32 {
    let target = if all { None } else { project.as_deref() };
    if target.is_none() && !all {
        eprintln!("请指定项目或使用 -a 清理全部");
        return 2;
    }
    if all && !yes && !confirm("确认清理全部缓存？") {
        return 0;
    }
    if let Some(project) = target
        && !yes
        && let Ok(instances) = crate::usecase::resolve_targets(project)
        && instances.len() > 1
        && !confirm(&format!(
            "确认清理项目 {project} 的 {} 个实例缓存？",
            instances.len()
        ))
    {
        return 0;
    }
    match crate::usecase::clean(target, dry_run) {
        Ok(results) => {
            render_rows(&results, &["路径", "已清理"], mode);
            0
        }
        Err(error) => report(error),
    }
}

/// 环境诊断。
fn doctor_command(source: &ConfigSource, mode: OutputMode) -> i32 {
    let repo = match load_repo(source) {
        Ok(repo) => repo,
        Err(code) => return code,
    };
    match crate::usecase::doctor(&repo) {
        Ok(results) => {
            render_rows(&results, &["检查项", "状态", "说明"], mode);
            if results.iter().all(|item| item.status == "OK") {
                0
            } else {
                3
            }
        }
        Err(error) => report(error),
    }
}

/// 生成 shell 补全脚本。
fn completion_command(shell: clap_complete::Shell) -> i32 {
    use clap::CommandFactory;
    let mut command = crate::cli::Cli::command();
    clap_complete::generate(shell, &mut command, "tms", &mut std::io::stdout());
    0
}

/// 启动项目。
#[allow(clippy::too_many_arguments)]
fn run_command(
    source: &ConfigSource,
    project: Option<String>,
    all: bool,
    item: Vec<String>,
    debug: bool,
    background: bool,
    http_port: Option<u16>,
    server_port: Option<u16>,
    jpda_port: Option<u16>,
    dry_run: bool,
    mode: OutputMode,
) -> i32 {
    let repo = match load_repo(source) {
        Ok(repo) => repo,
        Err(code) => return code,
    };
    let Some(project) = project.or_else(|| {
        prompt_choice(
            "选择项目",
            list_projects(&repo).iter().map(|entry| entry.name.clone()).collect(),
        )
    }) else {
        return report_missing_project();
    };
    let ports = match derive_ports(http_port, server_port, jpda_port) {
        Ok(ports) => ports,
        Err(error) => return report(error),
    };
    let request = RunRequest {
        project,
        items: item,
        all,
        debug,
        background,
        ports,
    };
    let plan = match resolve(&repo, &request) {
        Ok(plan) => plan,
        Err(error) => return report(error),
    };
    let contexts = build_contexts(&plan);
    let workspace = match crate::infra::workspace::workspace_dir(&plan.instance_id()) {
        Ok(workspace) => workspace,
        Err(error) => return report(crate::usecase::UsecaseError::Config(error.to_string())),
    };

    if dry_run {
        let view = to_view(&plan, &contexts, &workspace);
        println!("{}", serde_json::to_string_pretty(&view).expect("计划应可序列化"));
        return 0;
    }

    let _ = mode;
    match execute(&plan, &contexts) {
        Ok(()) => 0,
        Err(error) => report(error),
    }
}

/// 只覆盖 HTTP 端口时派生 Server 与 JPDA 端口。
fn derive_ports(
    http: Option<u16>,
    server: Option<u16>,
    jpda: Option<u16>,
) -> Result<Option<PortConfig>, UsecaseError> {
    let Some(http) = http else {
        return Ok((server.is_some() || jpda.is_some()).then_some(PortConfig {
            http: None,
            server,
            jpda,
        }));
    };
    if server.is_some() || jpda.is_some() {
        return Ok(Some(PortConfig {
            http: Some(http),
            server,
            jpda,
        }));
    }
    let server = http.checked_add(1).ok_or_else(|| {
        UsecaseError::Invalid(format!("HTTP 端口 {http} 无法派生 Server 端口"))
    })?;
    let jpda = http.checked_add(2).ok_or_else(|| {
        UsecaseError::Invalid(format!("HTTP 端口 {http} 无法派生 JPDA 端口"))
    })?;
    Ok(Some(PortConfig {
        http: Some(http),
        server: Some(server),
        jpda: Some(jpda),
    }))
}

/// 引导式初始化配置目录。
fn init(source: &ConfigSource, yes: bool) -> i32 {
    let files = [&source.global, &source.registry, &source.projects];
    let existing: Vec<&PathBuf> = files.iter().filter(|path| path.exists()).copied().collect();
    if !existing.is_empty() && !yes {
        match Confirm::new("配置文件已存在，是否覆盖？")
            .with_default(false)
            .prompt()
        {
            Ok(true) => {}
            Ok(false) => {
                println!("{}", success("已取消"));
                return 0;
            }
            Err(error) => {
                eprintln!("{error}");
                return 1;
            }
        }
    }

    let repo = match load(source) {
        Ok(repo) => repo,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    if let Err(error) = save_global(&repo).and_then(|_| save_registry(&repo)).and_then(|_| save_projects(&repo)) {
        eprintln!("{error}");
        return 1;
    }
    println!("配置已初始化: {}", source.dir.display());
    0
}

/// 分发配置命令。
fn config_command(action: ConfigCommand, source: &ConfigSource, mode: OutputMode) -> i32 {
    match action {
        ConfigCommand::Sample => {
            print!("{}", config_sample());
            0
        }
        ConfigCommand::Path => {
            println!("{}", config_path(source).display());
            0
        }
        ConfigCommand::Validate | ConfigCommand::Show => {
            let repo = match load(source) {
                Ok(repo) => repo,
                Err(error) => {
                    eprintln!("{error}");
                    return 3;
                }
            };
            match action {
                ConfigCommand::Validate => {
                    let issues = validate_config(&repo);
                    render_rows(&issues, &["文件", "问题"], mode);
                    if issues.is_empty() {
                        0
                    } else {
                        3
                    }
                }
                _ => {
                    let summary = show_config(&repo);
                    println!("{}", serde_json::to_string_pretty(&summary).expect("配置应可序列化"));
                    0
                }
            }
        }
    }
}

/// 加载配置，失败时打印错误。
fn load_repo(source: &ConfigSource) -> Result<ConfigRepo, i32> {
    match load(source) {
        Ok(repo) => Ok(repo),
        Err(error) => {
            eprintln!("{error}");
            Err(3)
        }
    }
}

/// 保存全部配置，失败时打印错误。
fn save_all(repo: &ConfigRepo) -> Result<(), i32> {
    save_global(repo)
        .and_then(|_| save_registry(repo))
        .and_then(|_| save_projects(repo))
        .map_err(|error| {
            eprintln!("{error}");
            1
        })
}

/// 输出用例错误。
/// 提示缺少项目参数并给出修复建议。
fn report_missing_project() -> i32 {
    eprintln!("{}", failure("未指定项目，请提供项目名或使用交互式选择"));
    2
}

/// 输出用例错误并返回对应退出码。
fn report(error: UsecaseError) -> i32 {
    eprintln!("{}", failure(&error.to_string()));
    match error {
        UsecaseError::Invalid(_) => 2,
        UsecaseError::Config(_) => 3,
        UsecaseError::NotFound(_) => 4,
        _ => 1,
    }
}

/// 分发项目命令。
fn project_command(action: ProjectCommand, source: &ConfigSource, mode: OutputMode, yes: bool) -> i32 {
    let mut repo = match load_repo(source) {
        Ok(repo) => repo,
        Err(code) => return code,
    };
    match action {
        ProjectCommand::List => {
            let projects = list_projects(&repo);
            render_rows(&projects, &["名称", "状态", "JDK", "Tomcat", "子项数"], mode);
            0
        }
        ProjectCommand::Show { name } => match show_project(&repo, &name) {
            Ok(project) => {
                render_one(
                    &ProjectDetail(project),
                    &["名称", "状态", "JDK", "Tomcat", "子项数", "JVM_OPTS"],
                    mode,
                );
                0
            }
            Err(error) => report(error),
        },
        ProjectCommand::Add {
            name,
            jdk,
            tomcat,
            http_port,
            server_port,
            jpda_port,
        } => {
            let ports = if http_port.is_some() || server_port.is_some() || jpda_port.is_some() {
                Some(PortConfig {
                    http: http_port,
                    server: server_port,
                    jpda: jpda_port,
                })
            } else {
                None
            };
            if let Err(error) = add_project(&mut repo, name.clone(), ports) {
                return report(error);
            }
            let jdk = jdk.or_else(|| {
                prompt_choice(
                    "选择 JDK",
                    list_jdks(&repo).iter().map(|entry| entry.name.clone()).collect(),
                )
            });
            let tomcat = tomcat.or_else(|| {
                prompt_choice(
                    "选择 Tomcat",
                    list_tomcats(&repo).iter().map(|entry| entry.name.clone()).collect(),
                )
            });
            if let Some(jdk) = jdk {
                match bind_jdk(&mut repo, &jdk, &name) {
                    Ok(()) => {}
                    Err(error) => return report(error),
                }
            }
            if let Some(tomcat) = tomcat {
                match bind_tomcat(&mut repo, &tomcat, &name) {
                    Ok(()) => {}
                    Err(error) => return report(error),
                }
            }
            match save_all(&repo) {
                Ok(()) => {
                    if !yes {
                        println!("{}", success(&format!("已添加项目 {name}")));
                    }
                    0
                }
                Err(code) => code,
            }
        }
        ProjectCommand::Remove { name } => {
            if !yes && !confirm(&format!("确认删除项目 {name}？")) {
                return 0;
            }
            match remove_project(&mut repo, &name).and_then(|_| save_all(&repo).map_err(|c| UsecaseError::Config(c.to_string()))) {
                Ok(()) => {
                    println!("{}", success(&format!("已删除项目 {name}")));
                    0
                }
                Err(error) => report(error),
            }
        }
        ProjectCommand::Rename { old, new } => {
            match rename_project(&mut repo, &old, &new)
                .and_then(|_| save_all(&repo).map_err(|code| UsecaseError::Config(code.to_string())))
            {
                Ok(()) => {
                    println!("{}", success(&format!("项目 {old} 已重命名为 {new}")));
                    0
                }
                Err(error) => report(error),
            }
        }
        ProjectCommand::Enable { name } => set_enabled(&mut repo, &name, true),
        ProjectCommand::Disable { name } => set_enabled(&mut repo, &name, false),
        ProjectCommand::Edit { name } => match edit_project(&repo, &name) {
            Ok(path) => open_editor(&path),
            Err(error) => report(error),
        },
        ProjectCommand::Item { action } => item_command(action, &mut repo, mode, yes),
    }
}

/// 设置项目启用状态并保存。
fn set_enabled(repo: &mut ConfigRepo, name: &str, enabled: bool) -> i32 {
    let result = if enabled {
        enable_project(repo, name)
    } else {
        disable_project(repo, name)
    };
    match result.and_then(|_| save_all(repo).map_err(|code| UsecaseError::Config(code.to_string()))) {
        Ok(()) => {
            println!(
                "{}",
                success(&format!(
                    "项目 {name} 已{}",
                    if enabled { "启用" } else { "禁用" }
                ))
            );
            0
        }
        Err(error) => report(error),
    }
}

/// 分发子项命令。
fn item_command(
    action: ItemCommand,
    repo: &mut ConfigRepo,
    mode: OutputMode,
    _yes: bool,
) -> i32 {
    match action {
        ItemCommand::List { project } => match list_items(repo, &project) {
            Ok(items) => {
                render_rows(&items, &["名称", "部署源", "Context 路径", "热部署"], mode);
                0
            }
            Err(error) => report(error),
        },
        ItemCommand::Add {
            project,
            name,
            doc_base,
            context_path,
            reloadable,
        } => {
            let entry = crate::infra::config::ItemEntry {
                name,
                doc_base,
                context_path,
                reloadable,
            };
            match add_item(repo, &project, entry).and_then(|_| {
                save_all(repo).map_err(|code| UsecaseError::Config(code.to_string()))
            }) {
                Ok(()) => {
                    println!("{}", success("已添加子项"));
                    0
                }
                Err(error) => report(error),
            }
        }
        ItemCommand::Remove { project, name } => {
            match remove_item(repo, &project, &name).and_then(|_| {
                save_all(repo).map_err(|code| UsecaseError::Config(code.to_string()))
            }) {
                Ok(()) => {
                    println!("{}", success(&format!("已删除子项 {name}")));
                    0
                }
                Err(error) => report(error),
            }
        }
    }
}

/// 分发 JDK 命令。
fn jdk_command(action: JdkCommand, source: &ConfigSource, mode: OutputMode, yes: bool) -> i32 {
    let mut repo = match load_repo(source) {
        Ok(repo) => repo,
        Err(code) => return code,
    };
    match action {
        JdkCommand::List => {
            render_rows(&list_jdks(&repo), &["名称", "路径", "版本", "架构"], mode);
            0
        }
        JdkCommand::Info { name } => match jdk_info(&repo, &name) {
            Ok(jdk) => {
                render_one(&jdk, &["名称", "路径", "版本", "架构"], mode);
                0
            }
            Err(error) => report(error),
        },
        JdkCommand::Add { name, path } => {
            let entry = crate::infra::config::JdkEntry {
                name,
                path,
                version: None,
                arch: None,
            };
            match add_jdk(&mut repo, entry).and_then(|_| {
                save_all(&repo).map_err(|code| UsecaseError::Config(code.to_string()))
            }) {
                Ok(()) => {
                    println!("{}", success("已注册 JDK"));
                    0
                }
                Err(error) => report(error),
            }
        }
        JdkCommand::Remove { name } => {
            if !yes && !confirm(&format!("确认删除 JDK {name}？")) {
                return 0;
            }
            match remove_jdk(&mut repo, &name).and_then(|_| {
                save_all(&repo).map_err(|code| UsecaseError::Config(code.to_string()))
            }) {
                Ok(()) => {
                    println!("{}", success(&format!("已删除 JDK {name}")));
                    0
                }
                Err(error) => report(error),
            }
        }
        JdkCommand::Default { name } => {
            match default_jdk(&mut repo, &name).and_then(|_| {
                save_all(&repo).map_err(|code| UsecaseError::Config(code.to_string()))
            }) {
                Ok(()) => {
                    println!("{}", success(&format!("默认 JDK 已设为 {name}")));
                    0
                }
                Err(error) => report(error),
            }
        }
        JdkCommand::Bind { name, project } => {
            match bind_jdk(&mut repo, &name, &project).and_then(|_| {
                save_all(&repo).map_err(|code| UsecaseError::Config(code.to_string()))
            }) {
                Ok(()) => {
                    println!(
                        "{}",
                        success(&format!("已将 JDK {name} 绑定到项目 {project}"))
                    );
                    0
                }
                Err(error) => report(error),
            }
        }
        JdkCommand::Detect => {
            let candidates = detect_jdks_usecase();
            if candidates.is_empty() {
                println!("未探测到 JDK");
                return 0;
            }
            let options: Vec<String> = candidates
                .iter()
                .map(|jdk| format!("{} @ {}", jdk.name, jdk.path.display()))
                .collect();
            let chosen = if std::io::stdin().is_terminal() {
                match MultiSelect::new("选择要注册的 JDK", options.clone()).prompt() {
                    Ok(chosen) => chosen,
                    Err(error) => {
                        eprintln!("{error}");
                        return 1;
                    }
                }
            } else {
                options.clone()
            };
            let mut added = 0;
            for (index, jdk) in candidates.iter().enumerate() {
                if chosen.contains(&options[index]) && add_jdk(&mut repo, jdk.clone()).is_ok() {
                    added += 1;
                }
            }
            if let Err(code) = save_all(&repo) {
                return code;
            }
            println!("{}", success(&format!("已注册 {added} 个 JDK")));
            0
        }
    }
}

/// 分发 Tomcat 命令。
fn tomcat_command(action: TomcatCommand, source: &ConfigSource, mode: OutputMode, yes: bool) -> i32 {
    let mut repo = match load_repo(source) {
        Ok(repo) => repo,
        Err(code) => return code,
    };
    match action {
        TomcatCommand::List => {
            render_rows(&list_tomcats(&repo), &["名称", "路径", "版本"], mode);
            0
        }
        TomcatCommand::Info { name } => match crate::usecase::list_tomcat_info(&repo, &name) {
            Ok(tomcat) => {
                render_one(&tomcat, &["名称", "路径", "版本"], mode);
                0
            }
            Err(error) => report(error),
        },
        TomcatCommand::Add { name, path } => {
            let entry = crate::infra::config::TomcatEntry {
                name,
                path,
                version: None,
            };
            match add_tomcat(&mut repo, entry).and_then(|_| {
                save_all(&repo).map_err(|code| UsecaseError::Config(code.to_string()))
            }) {
                Ok(()) => {
                    println!("{}", success("已注册 Tomcat"));
                    0
                }
                Err(error) => report(error),
            }
        }
        TomcatCommand::Remove { name } => {
            if !yes && !confirm(&format!("确认删除 Tomcat {name}？")) {
                return 0;
            }
            match remove_tomcat(&mut repo, &name).and_then(|_| {
                save_all(&repo).map_err(|code| UsecaseError::Config(code.to_string()))
            }) {
                Ok(()) => {
                    println!("{}", success(&format!("已删除 Tomcat {name}")));
                    0
                }
                Err(error) => report(error),
            }
        }
        TomcatCommand::Default { name } => {
            match default_tomcat(&mut repo, &name).and_then(|_| {
                save_all(&repo).map_err(|code| UsecaseError::Config(code.to_string()))
            }) {
                Ok(()) => {
                    println!("{}", success(&format!("默认 Tomcat 已设为 {name}")));
                    0
                }
                Err(error) => report(error),
            }
        }
        TomcatCommand::Bind { name, project } => {
            match bind_tomcat(&mut repo, &name, &project).and_then(|_| {
                save_all(&repo).map_err(|code| UsecaseError::Config(code.to_string()))
            }) {
                Ok(()) => {
                    println!(
                        "{}",
                        success(&format!("已将 Tomcat {name} 绑定到项目 {project}"))
                    );
                    0
                }
                Err(error) => report(error),
            }
        }
        TomcatCommand::Ports { name } => match crate::usecase::tomcat_ports(&repo, &name) {
            Ok(ports) => {
                render_rows(&ports, &["类型", "端口"], mode);
                0
            }
            Err(error) => report(error),
        },
        TomcatCommand::Detect => {
            let candidates = detect_tomcats_usecase();
            if candidates.is_empty() {
                println!("未探测到 Tomcat");
                return 0;
            }
            let options: Vec<String> = candidates
                .iter()
                .map(|tomcat| format!("{} @ {}", tomcat.name, tomcat.path.display()))
                .collect();
            let chosen = if std::io::stdin().is_terminal() {
                match MultiSelect::new("选择要注册的 Tomcat", options.clone()).prompt() {
                    Ok(chosen) => chosen,
                    Err(error) => {
                        eprintln!("{error}");
                        return 1;
                    }
                }
            } else {
                options.clone()
            };
            let mut added = 0;
            for (index, tomcat) in candidates.iter().enumerate() {
                if chosen.contains(&options[index]) && add_tomcat(&mut repo, tomcat.clone()).is_ok() {
                    added += 1;
                }
            }
            if let Err(code) = save_all(&repo) {
                return code;
            }
            println!("{}", success(&format!("已注册 {added} 个 Tomcat")));
            0
        }
    }
}

/// 在交互终端中从候选项中选择，非交互环境返回 None。
fn prompt_choice(message: &str, options: Vec<String>) -> Option<String> {
    if options.is_empty() || !std::io::stdin().is_terminal() {
        return None;
    }
    let mut choices = vec!["（不绑定）".to_string()];
    choices.extend(options);
    match Select::new(message, choices).prompt() {
        Ok(choice) if choice != "（不绑定）" => Some(choice),
        Ok(_) => None,
        Err(error) => {
            eprintln!("{error}");
            None
        }
    }
}

/// 显示确认提示。
fn confirm(message: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        return true;
    }
    match Confirm::new(message).with_default(false).prompt() {
        Ok(result) => result,
        Err(error) => {
            eprintln!("{error}");
            false
        }
    }
}

/// 用 $EDITOR 打开文件。
fn open_editor(path: &PathBuf) -> i32 {
    let editor = std::env::var("EDITOR").unwrap_or_else(|_| "vi".into());
    match std::process::Command::new(editor).arg(path).status() {
        Ok(status) if status.success() => 0,
        Ok(status) => {
            eprintln!("编辑器退出码: {status}");
            1
        }
        Err(error) => {
            eprintln!("无法启动编辑器: {error}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 验证只覆盖 HTTP 端口时派生相邻端口。
    #[test]
    fn derive_ports_from_http() {
        let ports = derive_ports(Some(18080), None, None)
            .expect("派生应成功")
            .expect("端口应存在");
        assert_eq!(ports.http, Some(18080));
        assert_eq!(ports.server, Some(18081));
        assert_eq!(ports.jpda, Some(18082));
    }

    /// 验证显式端口优先于派生值。
    #[test]
    fn derive_ports_explicit_wins() {
        let ports = derive_ports(Some(18080), Some(19005), Some(19000))
            .expect("派生应成功")
            .expect("端口应存在");
        assert_eq!(ports.server, Some(19005));
        assert_eq!(ports.jpda, Some(19000));
    }

    /// 验证端口溢出被拒绝。
    #[test]
    fn derive_ports_rejects_overflow() {
        assert!(matches!(
            derive_ports(Some(65534), None, None),
            Err(UsecaseError::Invalid(_))
        ));
        assert!(matches!(
            derive_ports(Some(65535), None, None),
            Err(UsecaseError::Invalid(_))
        ));
    }
}
