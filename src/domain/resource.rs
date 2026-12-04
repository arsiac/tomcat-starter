//! 运行时资源领域模型。

use std::path::PathBuf;

/// 已注册的 JDK。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Jdk {
    /// 注册表名称，供项目引用。
    pub name: String,
    /// JAVA_HOME 路径。
    pub path: PathBuf,
    /// JDK 版本，由探测自动填充。
    pub version: Option<String>,
    /// 架构，由探测自动填充。
    pub arch: Option<String>,
}

/// 已注册的 Tomcat。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tomcat {
    /// 注册表名称，供项目引用。
    pub name: String,
    /// CATALINA_HOME 路径。
    pub path: PathBuf,
    /// Tomcat 版本，由探测自动填充。
    pub version: Option<String>,
}
