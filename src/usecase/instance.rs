//! 运行实例管理用例。

use serde::Serialize;

use crate::domain::InstanceStatus;
use crate::infra::{process, workspace};
use crate::infra::workspace::InstanceState;

use super::error::UsecaseError;

/// 实例状态视图。
#[derive(Debug, Clone, Serialize)]
pub struct InstanceView {
    /// 项目名称。
    pub project: String,
    /// 进程 PID。
    pub pid: Option<u32>,
    /// 子项列表。
    pub items: Vec<String>,
    /// 端口信息。
    pub ports: PortView,
    /// 运行模式。
    pub mode: String,
    /// 是否后台运行。
    pub background: bool,
    /// 启动时间。
    pub started_at: u64,
    /// 实例状态。
    pub status: String,
}

/// 端口视图。
#[derive(Debug, Clone, Serialize)]
pub struct PortView {
    /// HTTP 端口。
    pub http: u16,
    /// Server 端口。
    pub server: u16,
    /// JPDA 端口。
    pub jpda: u16,
}

/// 列出所有实例，校正陈旧状态。
pub fn list_instances() -> Result<Vec<InstanceView>, UsecaseError> {
    let mut result = Vec::new();
    for (project, state) in workspace::scan_instances().map_err(to_error)? {
        let status = effective_status(&state);
        result.push(to_view(&project, &state, status));
    }
    Ok(result)
}

/// 查询指定项目的实例。
pub fn find_instance(project: &str) -> Result<Option<InstanceView>, UsecaseError> {
    let path = workspace::workspace_dir(project).map_err(to_error)?;
    let Some(state) = workspace::read_instance(&path).map_err(to_error)? else {
        return Ok(None);
    };
    let status = effective_status(&state);
    Ok(Some(to_view(project, &state, status)))
}

/// 停止指定项目的实例。
pub fn stop(project: &str) -> Result<(), UsecaseError> {
    let path = workspace::workspace_dir(project).map_err(to_error)?;
    let Some(mut state) = workspace::read_instance(&path).map_err(to_error)? else {
        return Err(UsecaseError::NotFound(format!("项目 {project} 没有运行实例")));
    };
    if let Some(pid) = state.pid
        && process::alive(pid)
    {
        process::terminate(pid).map_err(to_error)?;
    }
    state.pid = None;
    state.status = "stopped".into();
    workspace::save_state(&path, &state).map_err(to_error)?;
    Ok(())
}

/// 计算实例的有效状态，校正陈旧 pid。
fn effective_status(state: &InstanceState) -> InstanceStatus {
    match state.status.as_str() {
        "running" | "starting" if state.pid.is_some_and(process::alive) => {
            InstanceStatus::Running
        }
        "running" | "starting" => InstanceStatus::Error,
        other => workspace::parse_status(other),
    }
}

/// 将状态转换为视图。
fn to_view(project: &str, state: &InstanceState, status: InstanceStatus) -> InstanceView {
    InstanceView {
        project: project.into(),
        pid: state.pid,
        items: state.items.clone(),
        ports: PortView {
            http: state.ports.http,
            server: state.ports.server,
            jpda: state.ports.jpda,
        },
        mode: state.mode.clone(),
        background: state.background,
        started_at: state.started_at,
        status: match status {
            InstanceStatus::Starting => "starting".into(),
            InstanceStatus::Running => "running".into(),
            InstanceStatus::Stopped => "stopped".into(),
            InstanceStatus::Error => "error".into(),
        },
    }
}

/// 将 IO 错误转为用例错误。
fn to_error(error: std::io::Error) -> UsecaseError {
    UsecaseError::Config(error.to_string())
}
