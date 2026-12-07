//! 运行实例管理用例。

use std::path::PathBuf;

use serde::Serialize;

use crate::domain::InstanceStatus;
use crate::infra::{process, workspace};
use crate::infra::workspace::InstanceState;

use super::error::UsecaseError;

/// 实例状态视图。
#[derive(Debug, Clone, Serialize)]
pub struct InstanceView {
    /// 实例标识。
    pub id: String,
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

/// 实例定位目标。
pub struct InstanceTarget {
    /// 实例标识。
    pub id: String,
    /// 工作区路径。
    pub workspace: PathBuf,
    /// 实例状态。
    pub state: InstanceState,
}

/// 按实例 ID 或项目名解析目标实例。
pub fn resolve_targets(key: &str) -> Result<Vec<InstanceTarget>, UsecaseError> {
    let exact = workspace::workspace_dir(key)
        .map_err(to_error)?
        .join("instance.toml");
    if let Some(parent) = exact.parent()
        && exact.exists()
    {
        let state = workspace::read_instance(parent).map_err(to_error)?;
        if let Some(state) = state {
            return Ok(vec![InstanceTarget {
                id: key.to_string(),
                workspace: parent.to_path_buf(),
                state,
            }]);
        }
    }

    let mut targets: Vec<InstanceTarget> = workspace::scan_instances()
        .map_err(to_error)?
        .into_iter()
        .filter(|(_, state)| state.project == key || state.instance == key)
        .map(|(id, state)| {
            let workspace = workspace::workspace_dir(&id).map_err(to_error)?;
            Ok(InstanceTarget {
                id,
                workspace,
                state,
            })
        })
        .collect::<Result<_, UsecaseError>>()?;
    if targets.is_empty() {
        return Err(UsecaseError::NotFound(format!("{key} 没有实例")));
    }
    targets.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(targets)
}

/// 列出所有实例，校正陈旧状态。
pub fn list_instances() -> Result<Vec<InstanceView>, UsecaseError> {
    let mut result = Vec::new();
    for (id, state) in workspace::scan_instances().map_err(to_error)? {
        let status = effective_status(&state);
        result.push(to_view(&id, &state, status));
    }
    Ok(result)
}

/// 查询指定实例 ID 或项目名的首个实例。
pub fn find_instance(target: &str) -> Result<Option<InstanceView>, UsecaseError> {
    let Some(found) = resolve_targets(target)?.into_iter().next() else {
        return Ok(None);
    };
    let status = effective_status(&found.state);
    Ok(Some(to_view(&found.id, &found.state, status)))
}

/// 停止指定实例或项目的全部实例。
pub fn stop(target: &str) -> Result<(), UsecaseError> {
    let targets = resolve_targets(target)?;
    for item in targets {
        if let Some(pid) = item.state.pid
            && process::alive(pid)
        {
            process::terminate(pid).map_err(to_error)?;
        }
        let mut state = item.state;
        state.pid = None;
        state.status = "stopped".into();
        workspace::save_state(&item.workspace, &state).map_err(to_error)?;
    }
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
fn to_view(id: &str, state: &InstanceState, status: InstanceStatus) -> InstanceView {
    InstanceView {
        id: id.to_string(),
        project: if state.project.is_empty() {
            id.to_string()
        } else {
            state.project.clone()
        },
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// 在工作区写入测试用实例状态。
    fn write_state(id: &str, project: &str) {
        let dir = workspace::workspace_dir(id).expect("工作区路径应可确定");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("工作区应可创建");
        let content = format!(
            "pid = 0\nproject = \"{project}\"\ninstance = \"{id}\"\nitems = []\nmode = \"normal\"\nbackground = false\nstarted_at = 0\nstatus = \"stopped\"\n\n[ports]\nhttp = 8080\nserver = 8005\njpda = 8000\n"
        );
        fs::write(dir.join("instance.toml"), content).expect("状态应可写入");
    }

    /// 验证按实例 ID 精确匹配、按项目名匹配多个实例。
    #[test]
    fn resolve_targets_matches_id_and_project() {
        let id = format!("tms-resolve-id-{}", std::process::id());
        let project = format!("tms-resolve-project-{}", std::process::id());
        let first = format!("{project}-a");
        let second = format!("{project}-b");
        write_state(&id, "unused");
        write_state(&first, &project);
        write_state(&second, &project);

        let exact = resolve_targets(&id).expect("精确匹配应成功");
        assert_eq!(exact.len(), 1);
        assert_eq!(exact[0].id, id);

        let all = resolve_targets(&project).expect("项目名匹配应成功");
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, first);
        assert_eq!(all[1].id, second);

        assert!(matches!(
            resolve_targets("tms-resolve-none"),
            Err(UsecaseError::NotFound(_))
        ));
        for workspace in [id, first, second] {
            let dir = workspace::workspace_dir(&workspace).expect("路径应可确定");
            fs::remove_dir_all(dir).ok();
        }
    }
}
