//! 输出渲染：表格、JSON 与纯文本。

use std::sync::atomic::{AtomicBool, Ordering};

use comfy_table::{presets::UTF8_FULL, Cell, Color, Table};
use owo_colors::OwoColorize;
use serde::Serialize;

/// 全局颜色开关。
static COLOR_ENABLED: AtomicBool = AtomicBool::new(true);

/// 设置全局颜色开关。
pub fn set_color(enabled: bool) {
    COLOR_ENABLED.store(enabled, Ordering::Relaxed);
}

/// 返回颜色是否启用。
pub fn color_enabled() -> bool {
    COLOR_ENABLED.load(Ordering::Relaxed)
}

/// 为成功消息着色。
pub fn success(message: &str) -> String {
    if color_enabled() {
        message.green().to_string()
    } else {
        message.to_string()
    }
}

/// 为失败消息着色。
pub fn failure(message: &str) -> String {
    if color_enabled() {
        message.red().to_string()
    } else {
        message.to_string()
    }
}

/// 输出模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputMode {
    /// 表格输出。
    Table,
    /// JSON 输出。
    Json,
    /// 纯文本输出。
    Plain,
}

impl OutputMode {
    /// 根据 json 与 plain 标志选择输出模式。
    pub fn from_flags(json: bool, plain: bool) -> Self {
        if json {
            Self::Json
        } else if plain {
            Self::Plain
        } else {
            Self::Table
        }
    }
}

/// 渲染一组可序列化数据。
///
/// JSON 模式输出结构化数组，其余模式按表格列渲染。
pub fn render_rows<T: Serialize + TableRow>(rows: &[T], headers: &[&str], mode: OutputMode) {
    match mode {
        OutputMode::Json => {
            println!("{}", serde_json::to_string_pretty(rows).expect("数据应可序列化"));
        }
        OutputMode::Table => {
            let mut table = Table::new();
            table.load_style(UTF8_FULL);
            table.set_header(headers.iter().map(|header| {
                let cell = Cell::new(*header);
                if color_enabled() {
                    cell.fg(Color::Cyan)
                } else {
                    cell
                }
            }));
            for row in rows {
                table.add_row(row.cells());
            }
            println!("{table}");
        }
        OutputMode::Plain => {
            for row in rows {
                println!("{}", row.cells().join("\t"));
            }
        }
    }
}

/// 渲染单条可序列化数据。
pub fn render_one<T: Serialize + TableRow>(row: &T, headers: &[&str], mode: OutputMode) {
    render_rows(std::slice::from_ref(row), headers, mode);
}

/// 可渲染为表格行的数据。
pub trait TableRow {
    /// 返回各单元格文本。
    fn cells(&self) -> Vec<String>;
}

impl TableRow for crate::infra::config::ProjectEntry {
    /// 返回项目概览行。
    fn cells(&self) -> Vec<String> {
        vec![
            self.name.clone(),
            if self.enabled { "启用" } else { "禁用" }.into(),
            self.jdk.clone().unwrap_or_else(|| "-".into()),
            self.tomcat.clone().unwrap_or_else(|| "-".into()),
            self.items.len().to_string(),
        ]
    }
}

/// 项目详情视图，仅在概览之外展示 JVM_OPTS。
#[derive(Debug, Clone, Serialize)]
#[serde(transparent)]
pub struct ProjectDetail(pub crate::infra::config::ProjectEntry);

impl TableRow for ProjectDetail {
    /// 返回项目详情行。
    fn cells(&self) -> Vec<String> {
        let mut cells = self.0.cells();
        cells.push(self.0.jvm_opts.clone().unwrap_or_else(|| "-".into()));
        cells
    }
}

impl TableRow for crate::infra::config::ItemEntry {
    /// 返回子项概览行。
    fn cells(&self) -> Vec<String> {
        vec![
            self.name.clone(),
            self.doc_base.display().to_string(),
            self.context_path.clone().unwrap_or_else(|| "-".into()),
            self.reloadable
                .map(|value| value.to_string())
                .unwrap_or_else(|| "推断".into()),
        ]
    }
}

impl TableRow for crate::infra::config::JdkEntry {
    /// 返回 JDK 概览行。
    fn cells(&self) -> Vec<String> {
        vec![
            self.name.clone(),
            self.path.display().to_string(),
            self.version.clone().unwrap_or_else(|| "-".into()),
            self.arch.clone().unwrap_or_else(|| "-".into()),
        ]
    }
}

impl TableRow for crate::infra::config::TomcatEntry {
    /// 返回 Tomcat 概览行。
    fn cells(&self) -> Vec<String> {
        vec![
            self.name.clone(),
            self.path.display().to_string(),
            self.version.clone().unwrap_or_else(|| "-".into()),
        ]
    }
}

impl TableRow for crate::infra::config::ConfigIssue {
    /// 返回配置问题行。
    fn cells(&self) -> Vec<String> {
        vec![self.file.clone(), self.message.clone()]
    }
}

impl TableRow for crate::usecase::PortInfo {
    /// 返回端口占位行。
    fn cells(&self) -> Vec<String> {
        vec![self.kind.clone(), self.port.to_string()]
    }
}

impl TableRow for crate::usecase::InstanceView {
    /// 返回实例状态行。
    fn cells(&self) -> Vec<String> {
        vec![
            self.id.clone(),
            self.project.clone(),
            self.pid.map(|pid| pid.to_string()).unwrap_or_else(|| "-".into()),
            self.items.join(", "),
            self.ports.http.to_string(),
            self.status.clone(),
        ]
    }
}

impl TableRow for crate::usecase::CheckResult {
    /// 返回诊断结果行。
    fn cells(&self) -> Vec<String> {
        vec![self.name.clone(), self.status.clone(), self.message.clone()]
    }
}

impl TableRow for crate::usecase::CleanResult {
    /// 返回清理结果行。
    fn cells(&self) -> Vec<String> {
        vec![
            self.path.clone(),
            if self.removed { "是" } else { "预览" }.into(),
        ]
    }
}
