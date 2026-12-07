//! 运行编排用例。

use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::domain::{Context, Instance, InstanceStatus, RunMode, RunOptions, RunPlan, instance_id};
use crate::infra::config::{ConfigRepo, PortConfig};
use crate::infra::{process, tomcat, workspace};

use super::error::UsecaseError;

/// 运行请求参数。
#[derive(Debug, Clone)]
pub struct RunRequest {
    /// 项目名称。
    pub project: String,
    /// 指定子项名称，为空表示全部。
    pub items: Vec<String>,
    /// 是否部署全部子项。
    pub all: bool,
    /// 是否启用 JPDA 调试。
    pub debug: bool,
    /// 是否后台运行。
    pub background: bool,
    /// 命令行端口覆盖。
    pub ports: Option<PortConfig>,
}

/// 运行计划视图，用于输出。
#[derive(Debug, Clone, Serialize)]
pub struct RunPlanView {
    /// 项目名称。
    pub project: String,
    /// 实例标识。
    pub instance_id: String,
    /// 子项名称列表。
    pub items: Vec<String>,
    /// Context 路径列表。
    pub contexts: Vec<String>,
    /// 端口配置。
    pub ports: PortConfig,
    /// 运行模式。
    pub mode: String,
    /// 注入 CATALINA_OPTS 的 JVM 参数。
    pub jvm_opts: Option<String>,
    /// 是否后台运行。
    pub background: bool,
    /// CATALINA_BASE 路径。
    pub workspace: PathBuf,
}

/// 解析运行计划：选项目、选子项、合并运行时、预检。
pub fn resolve(repo: &ConfigRepo, request: &RunRequest) -> Result<RunPlan, UsecaseError> {
    let project = repo
        .build_projects()
        .into_iter()
        .find(|project| project.name == request.project)
        .ok_or_else(|| UsecaseError::NotFound(request.project.clone()))?;

    let items: Vec<_> = if request.all || request.items.is_empty() {
        project.items.clone()
    } else {
        project
            .items
            .iter()
            .filter(|item| request.items.contains(&item.name))
            .cloned()
            .collect()
    };
    if items.is_empty() {
        return Err(UsecaseError::Invalid("未选择任何子项".into()));
    }
    for item in &items {
        if !item.doc_base.exists() {
            return Err(UsecaseError::MissingFile(item.doc_base.clone()));
        }
    }

    let runtime = repo
        .resolve_runtime(&project.runtime_override, request.ports)
        .map_err(|error| UsecaseError::Config(error.to_string()))?;
    if !runtime.ports.is_valid() {
        return Err(UsecaseError::Invalid("端口超出有效范围".into()));
    }

    let item_names: Vec<String> = items.iter().map(|item| item.name.clone()).collect();
    let instance = instance_id(&project.name, &item_names);
    let workspace = workspace::workspace_dir(&instance)
        .map_err(|error| UsecaseError::Config(error.to_string()))?;
    ensure_not_running(&workspace)?;
    let occupied = process::check_ports(&runtime.ports);
    if !occupied.is_empty() {
        return Err(UsecaseError::Invalid(format!(
            "端口已被占用: {}（请先停止占用进程或修改端口）",
            occupied
                .iter()
                .map(u16::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }

    Ok(RunPlan {
        project,
        items,
        runtime,
        options: RunOptions {
            mode: if request.debug {
                RunMode::Debug
            } else {
                RunMode::Normal
            },
            background: request.background,
        },
    })
}

/// 构造部署上下文列表。
pub fn build_contexts(plan: &RunPlan) -> Vec<Context> {
    plan.items
        .iter()
        .map(|item| Context {
            path: item.context_path.clone(),
            doc_base: item.doc_base.clone(),
            reloadable: item.is_reloadable(),
            item: item.clone(),
        })
        .collect()
}

/// 生成运行计划视图。
pub fn to_view(plan: &RunPlan, contexts: &[Context], workspace: &Path) -> RunPlanView {
    let ports = &plan.runtime.ports;
    RunPlanView {
        project: plan.project.name.clone(),
        instance_id: plan.instance_id(),
        items: plan.items.iter().map(|item| item.name.clone()).collect(),
        contexts: contexts.iter().map(|context| context.path.clone()).collect(),
        ports: PortConfig {
            http: Some(ports.http),
            server: Some(ports.server),
            jpda: Some(ports.jpda),
        },
        mode: match plan.options.mode {
            RunMode::Normal => "normal".into(),
            RunMode::Debug => "debug".into(),
        },
        jvm_opts: plan.runtime.jvm_opts.clone(),
        background: plan.options.background,
        workspace: workspace.to_path_buf(),
    }
}

/// 执行运行：准备、定制、启动。
pub fn execute(plan: &RunPlan, contexts: &[Context]) -> Result<(), UsecaseError> {
    let workspace = prepare(plan)?;
    customize(&workspace, contexts, plan)?;
    launch(plan, contexts, &workspace)
}

/// 准备工作区。
fn prepare(plan: &RunPlan) -> Result<PathBuf, UsecaseError> {
    workspace::prepare(plan).map_err(io_error)
}

/// 改写 Tomcat 配置。
fn customize(workspace: &Path, contexts: &[Context], plan: &RunPlan) -> Result<(), UsecaseError> {
    tomcat::customize(workspace, contexts, &plan.runtime.ports).map_err(io_error)
}

/// 启动进程并写入实例状态。
fn launch(
    plan: &RunPlan,
    contexts: &[Context],
    workspace: &Path,
) -> Result<(), UsecaseError> {
    let mut instance = Instance {
        plan: plan.clone(),
        contexts: contexts.to_vec(),
        workspace: workspace.to_path_buf(),
        status_file: workspace.join("instance.toml"),
        process: None,
        status: InstanceStatus::Starting,
    };
    workspace::write_instance(&instance).map_err(io_error)?;

    let mut child = process::spawn(plan, workspace, plan.options.background).map_err(io_error)?;
    instance.process = Some(child.id());
    instance.status = InstanceStatus::Running;
    workspace::write_instance(&instance).map_err(io_error)?;

    let instance_id = plan.instance_id();
    println!("已启动实例 {instance_id}，日志：tms logs -f {instance_id}");

    if plan.options.background {
        return Ok(());
    }

    let status = process::wait(&mut child).map_err(io_error)?;
    instance.status = if status.success() {
        InstanceStatus::Stopped
    } else {
        InstanceStatus::Error
    };
    instance.process = None;
    workspace::write_instance(&instance).map_err(io_error)?;
    workspace::remove_instance(workspace).map_err(io_error)?;
    Ok(())
}

/// 将 IO 错误转为用例错误。
fn io_error(error: io::Error) -> UsecaseError {
    UsecaseError::Config(error.to_string())
}

/// 确保项目没有正在运行的实例。
fn ensure_not_running(workspace: &std::path::Path) -> Result<(), UsecaseError> {
    let Some(state) = workspace::read_instance(workspace).map_err(io_error)? else {
        return Ok(());
    };
    if state.pid.is_some_and(process::alive) {
        return Err(UsecaseError::AlreadyExists(format!(
            "项目 {} 已有运行实例",
            state.project
        )));
    }
    Ok(())
}
