//! CATALINA_BASE 工作区管理。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::domain::{Instance, InstanceStatus, RunMode, RunPlan};

use super::paths::cache_dir;

/// 实例状态文件结构。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceState {
    /// 进程 PID。
    pub pid: Option<u32>,
    /// 项目名称。
    pub project: String,
    /// 实例标识，旧状态文件缺省时为空。
    #[serde(default)]
    pub instance: String,
    /// 已部署子项名称。
    pub items: Vec<String>,
    /// 端口集合。
    pub ports: PortState,
    /// 运行模式。
    pub mode: String,
    /// 是否后台运行。
    pub background: bool,
    /// 启动时间戳（秒）。
    pub started_at: u64,
    /// 实例状态。
    pub status: String,
}

/// 实例状态中的端口集合。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortState {
    /// HTTP 端口。
    pub http: u16,
    /// Server 端口。
    pub server: u16,
    /// JPDA 端口。
    pub jpda: u16,
}

/// 返回指定项目的工作区目录，始终为绝对路径。
pub fn workspace_dir(project: &str) -> io::Result<PathBuf> {
    let base = cache_dir().map_err(|error| io::Error::other(error.to_string()))?;
    let path = base.join(project);
    if path.is_absolute() {
        return Ok(path);
    }
    Ok(std::env::current_dir()?.join(path))
}

/// 准备工作区：创建目录并复制 Tomcat 配置。
pub fn prepare(plan: &RunPlan) -> io::Result<PathBuf> {
    let workspace = workspace_dir(&plan.instance_id())?;
    fs::create_dir_all(workspace.join("conf"))?;
    for dir in ["logs", "work", "temp"] {
        fs::create_dir_all(workspace.join(dir))?;
    }
    copy_dir_contents(&plan.runtime.tomcat_home.join("conf"), &workspace.join("conf"))?;
    Ok(workspace)
}

/// 递归复制目录下的所有文件。
fn copy_dir_contents(source: &Path, target: &Path) -> io::Result<()> {
    if !source.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let path = entry.path();
        let destination = target.join(entry.file_name());
        if path.is_dir() {
            fs::create_dir_all(&destination)?;
            copy_dir_contents(&path, &destination)?;
        } else {
            fs::copy(&path, &destination)?;
        }
    }
    Ok(())
}

/// 写入实例状态文件。
pub fn write_instance(instance: &Instance) -> io::Result<()> {
    let state = InstanceState {
        pid: instance.process,
        project: instance.plan.project.name.clone(),
        instance: instance.plan.instance_id(),
        items: instance.contexts.iter().map(|c| c.item.name.clone()).collect(),
        ports: PortState {
            http: instance.plan.runtime.ports.http,
            server: instance.plan.runtime.ports.server,
            jpda: instance.plan.runtime.ports.jpda,
        },
        mode: match instance.plan.options.mode {
            RunMode::Normal => "normal".into(),
            RunMode::Debug => "debug".into(),
        },
        background: instance.plan.options.background,
        started_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        status: status_text(instance.status).into(),
    };
    let content = toml::to_string_pretty(&state)
        .map_err(|error| io::Error::other(error.to_string()))?;
    fs::write(&instance.status_file, content)
}

/// 直接保存实例状态。
pub fn save_state(workspace: &Path, state: &InstanceState) -> io::Result<()> {
    let content = toml::to_string_pretty(state).map_err(|error| io::Error::other(error.to_string()))?;
    fs::write(workspace.join("instance.toml"), content)
}

/// 删除实例状态文件。
pub fn remove_instance(workspace: &Path) -> io::Result<()> {
    let status_file = workspace.join("instance.toml");
    if status_file.exists() {
        fs::remove_file(status_file)?;
    }
    Ok(())
}

/// 扫描所有项目工作区，返回各自的实例状态。
pub fn scan_instances() -> io::Result<Vec<(String, InstanceState)>> {
    let base = cache_dir().map_err(|error| io::Error::other(error.to_string()))?;
    if !base.exists() {
        return Ok(Vec::new());
    }
    let mut result = Vec::new();
    for entry in fs::read_dir(base)? {
        let entry = entry?;
        if !entry.path().is_dir() {
            continue;
        }
        let project = entry.file_name().to_string_lossy().into_owned();
        if let Ok(Some(state)) = read_instance(&entry.path()) {
            result.push((project, state));
        }
    }
    Ok(result)
}

/// 读取指定项目的工作区状态。
pub fn read_instance(workspace: &Path) -> io::Result<Option<InstanceState>> {
    let path = workspace.join("instance.toml");
    if !path.exists() {
        return Ok(None);
    }
    let content = fs::read_to_string(path)?;
    let state = toml::from_str(&content).map_err(io::Error::other)?;
    Ok(Some(state))
}

/// 将状态文本解析为领域状态。
pub fn parse_status(text: &str) -> InstanceStatus {
    match text {
        "running" => InstanceStatus::Running,
        "stopped" => InstanceStatus::Stopped,
        "error" => InstanceStatus::Error,
        _ => InstanceStatus::Starting,
    }
}

/// 将领域状态转换为文本。
fn status_text(status: InstanceStatus) -> &'static str {
    match status {
        InstanceStatus::Starting => "starting",
        InstanceStatus::Running => "running",
        InstanceStatus::Stopped => "stopped",
        InstanceStatus::Error => "error",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 验证状态文本解析。
    #[test]
    fn status_roundtrip() {
        assert_eq!(parse_status("running"), InstanceStatus::Running);
        assert_eq!(parse_status("stopped"), InstanceStatus::Stopped);
        assert_eq!(parse_status("error"), InstanceStatus::Error);
        assert_eq!(parse_status("unknown"), InstanceStatus::Starting);
    }

    /// 验证项目工作区路径基于缓存目录。
    #[test]
    fn workspace_path() {
        let path = workspace_dir("demo").expect("路径应可确定");
        assert!(path.ends_with("demo"));
    }

    /// 验证旧状态文件缺少 instance 字段时仍可读取。
    #[test]
    fn legacy_state_without_instance_field() {
        let dir = std::env::temp_dir().join(format!("tms-legacy-state-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("临时目录应可创建");
        fs::write(
            dir.join("instance.toml"),
            "pid = 0\nproject = \"demo\"\nitems = []\nmode = \"normal\"\nbackground = false\nstarted_at = 0\nstatus = \"stopped\"\n\n[ports]\nhttp = 8080\nserver = 8005\njpda = 8000\n",
        )
        .expect("状态应可写入");
        let state = read_instance(&dir)
            .expect("状态应可读")
            .expect("状态应存在");
        assert_eq!(state.project, "demo");
        assert_eq!(state.instance, "");
        fs::remove_dir_all(dir).ok();
    }
}
