//! 配置文件的 serde 数据结构。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::domain::PortSet;

/// 布尔字段默认值 true。
fn default_true() -> bool {
    true
}

/// 全局配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GlobalConfig {
    /// 默认运行时配置。
    pub default: DefaultSection,
    /// 运行行为配置。
    pub run: RunSection,
    /// 日志配置。
    pub log: LogConfig,
    /// CLI 行为配置。
    pub cli: CliSection,
}

impl Default for GlobalConfig {
    /// 返回各段的默认值。
    fn default() -> Self {
        Self {
            default: DefaultSection::default(),
            run: RunSection::default(),
            log: LogConfig::default(),
            cli: CliSection::default(),
        }
    }
}

/// 默认运行时配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DefaultSection {
    /// 默认 JDK 注册表名称或路径。
    pub jdk: Option<String>,
    /// 默认 Tomcat 注册表名称或路径。
    pub tomcat: Option<String>,
    /// 默认端口集合。
    pub ports: PortConfig,
}

impl Default for DefaultSection {
    /// 返回未指定 JDK/Tomcat 与默认端口的配置。
    fn default() -> Self {
        Self {
            jdk: None,
            tomcat: None,
            ports: PortConfig::default(),
        }
    }
}

/// 端口配置，字段未配置时为 None。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct PortConfig {
    /// HTTP 端口。
    pub http: Option<u16>,
    /// Server 端口。
    pub server: Option<u16>,
    /// JPDA 调试端口。
    pub jpda: Option<u16>,
}

impl PortConfig {
    /// 将已配置端口应用到基础端口集合。
    pub fn apply_to(&self, base: PortSet) -> PortSet {
        PortSet {
            http: self.http.filter(|&p| p != 0).unwrap_or(base.http),
            server: self.server.filter(|&p| p != 0).unwrap_or(base.server),
            jpda: self.jpda.filter(|&p| p != 0).unwrap_or(base.jpda),
        }
    }

    /// 构造用于示例输出的完整端口配置。
    pub fn sample() -> Self {
        Self {
            http: Some(8080),
            server: Some(8005),
            jpda: Some(8000),
        }
    }

    /// 转换为端口覆盖集合，未配置字段用 0 表示不覆盖。
    pub fn to_override(&self) -> PortSet {
        PortSet {
            http: self.http.unwrap_or(0),
            server: self.server.unwrap_or(0),
            jpda: self.jpda.unwrap_or(0),
        }
    }
}

/// 运行行为配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RunSection {
    /// 启动前是否清理项目旧缓存。
    pub auto_clean: bool,
    /// 是否等待 Tomcat 启动就绪。
    pub wait_ready: bool,
    /// 就绪等待超时秒数。
    pub ready_timeout: u64,
    /// 窗口标题模板。
    pub title_template: String,
}

impl Default for RunSection {
    /// 返回默认的运行行为配置。
    fn default() -> Self {
        Self {
            auto_clean: false,
            wait_ready: true,
            ready_timeout: 30,
            title_template: "{project}".into(),
        }
    }
}

/// 日志配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LogConfig {
    /// 日志级别。
    pub level: String,
    /// 是否显示时间戳。
    pub show_timestamp: bool,
    /// 是否显示位置信息。
    pub show_target: bool,
    /// 是否写文件日志。
    pub file: bool,
}

impl Default for LogConfig {
    /// 返回 info 级且无时间戳与位置的日志配置。
    fn default() -> Self {
        Self {
            level: "info".into(),
            show_timestamp: false,
            show_target: false,
            file: false,
        }
    }
}

/// CLI 行为配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CliSection {
    /// 是否彩色输出。
    pub color: bool,
    /// 是否允许交互式提示。
    pub interactive: bool,
    /// 是否对危险操作二次确认。
    pub confirm_destructive: bool,
}

impl Default for CliSection {
    /// 返回全部启用的 CLI 行为配置。
    fn default() -> Self {
        Self {
            color: true,
            interactive: true,
            confirm_destructive: true,
        }
    }
}

/// 运行时注册表配置。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RegistryConfig {
    /// JDK 注册条目。
    #[serde(default)]
    pub jdk: Vec<JdkEntry>,
    /// Tomcat 注册条目。
    #[serde(default)]
    pub tomcat: Vec<TomcatEntry>,
}

/// JDK 注册条目。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JdkEntry {
    /// 注册表名称，供项目引用。
    pub name: String,
    /// JAVA_HOME 路径。
    pub path: PathBuf,
    /// JDK 版本，由探测自动填充。
    #[serde(default)]
    pub version: Option<String>,
    /// 架构，由探测自动填充。
    #[serde(default)]
    pub arch: Option<String>,
}

/// Tomcat 注册条目。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TomcatEntry {
    /// 注册表名称，供项目引用。
    pub name: String,
    /// CATALINA_HOME 路径。
    pub path: PathBuf,
    /// Tomcat 版本，由探测自动填充。
    #[serde(default)]
    pub version: Option<String>,
}

/// 项目注册表配置。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectsConfig {
    /// 项目条目。
    #[serde(default, rename = "project")]
    pub projects: Vec<ProjectEntry>,
}

/// 项目条目。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectEntry {
    /// 项目名称，全局唯一。
    pub name: String,
    /// 是否启用。
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// JDK 注册表名称或路径。
    #[serde(default)]
    pub jdk: Option<String>,
    /// Tomcat 注册表名称或路径。
    #[serde(default)]
    pub tomcat: Option<String>,
    /// 项目级端口覆盖。
    #[serde(default)]
    pub ports: Option<PortConfig>,
    /// 项目级 JVM 参数，启动时注入 CATALINA_OPTS。
    #[serde(default)]
    pub jvm_opts: Option<String>,
    /// 子项条目。
    #[serde(default, rename = "item")]
    pub items: Vec<ItemEntry>,
}

/// 子项条目。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemEntry {
    /// 子项名称，项目内唯一。
    pub name: String,
    /// 部署源路径，指向原 war 或目录。
    pub doc_base: PathBuf,
    /// Context 访问路径。
    #[serde(default, rename = "context-path")]
    pub context_path: Option<String>,
    /// 是否开启热部署。
    #[serde(default)]
    pub reloadable: Option<bool>,
}
