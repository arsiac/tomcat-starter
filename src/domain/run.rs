//! 运行计划领域模型。

use std::path::PathBuf;

use super::{Item, Project, Runtime};

/// 运行模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunMode {
    /// 常规运行。
    Normal,
    /// JPDA 调试模式。
    Debug,
}

/// 运行选项。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunOptions {
    /// 运行模式。
    pub mode: RunMode,
    /// 是否后台运行。
    pub background: bool,
}

impl Default for RunOptions {
    /// 返回前台常规运行的默认选项。
    fn default() -> Self {
        Self {
            mode: RunMode::Normal,
            background: false,
        }
    }
}

/// 运行计划：一次运行对应一个 Tomcat 实例。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunPlan {
    /// 目标项目。
    pub project: Project,
    /// 选中的子项，共用一个 Tomcat。
    pub items: Vec<Item>,
    /// 已完成合并的最终运行时。
    pub runtime: Runtime,
    /// 运行选项。
    pub options: RunOptions,
}

impl RunPlan {
    /// 生成实例标识，由项目名派生。
    pub fn instance_id(&self) -> &str {
        &self.project.name
    }
}

/// Tomcat 中的部署上下文。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    /// 对应的子项。
    pub item: Item,
    /// Context 访问路径。
    pub path: String,
    /// 部署源绝对路径。
    pub doc_base: PathBuf,
    /// 是否开启热部署。
    pub reloadable: bool,
}
