//! 运行实例领域模型。

use std::path::PathBuf;

use super::{Context, RunPlan};

/// 运行实例状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceStatus {
    /// 启动中。
    Starting,
    /// 运行中。
    Running,
    /// 已停止。
    Stopped,
    /// 异常。
    Error,
}

/// 运行实例：一次启动产生的进程与状态记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instance {
    /// 产生该实例的运行计划。
    pub plan: RunPlan,
    /// 已部署的上下文列表。
    pub contexts: Vec<Context>,
    /// 工作目录，即 CATALINA_BASE。
    pub workspace: PathBuf,
    /// 状态文件路径。
    pub status_file: PathBuf,
    /// 进程 PID，后台运行时保留。
    pub process: Option<u32>,
    /// 实例当前状态。
    pub status: InstanceStatus,
}
