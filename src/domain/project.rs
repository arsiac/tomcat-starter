//! 项目与子项领域模型。

use std::path::{Path, PathBuf};

use super::PortSet;

/// 部署单元类型，由 doc_base 的路径形态推断。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeployableKind {
    /// doc_base 指向 war 文件。
    War,
    /// doc_base 指向已展开的 webapp 目录。
    Directory,
}

/// 运行时覆盖配置，未指定的字段继承上级。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuntimeOverride {
    /// JDK 注册表名称或路径。
    pub jdk: Option<String>,
    /// Tomcat 注册表名称或路径。
    pub tomcat: Option<String>,
    /// 端口集合覆盖。
    pub ports: Option<PortSet>,
}

/// 子项：一个可部署单元。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// 子项名称，项目内唯一。
    pub name: String,
    /// 部署源路径，指向原 war 或目录，不复制进 Tomcat。
    pub doc_base: PathBuf,
    /// Context 访问路径，项目内唯一。
    pub context_path: String,
    /// 是否开启热部署；None 时按部署类型推断。
    pub reloadable: Option<bool>,
}

impl Item {
    /// 推断部署单元类型。
    ///
    /// 路径是目录时为 Directory，否则为 War。
    ///
    /// # 示例
    /// ```
    /// # use tms::domain::{DeployableKind, Item};
    /// # use std::path::PathBuf;
    /// let item = Item { name: "web".into(), doc_base: PathBuf::from("app.war"),
    ///     context_path: "/web".into(), reloadable: None };
    /// assert_eq!(item.kind(), DeployableKind::War);
    /// ```
    pub fn kind(&self) -> DeployableKind {
        if self.doc_base.is_dir() {
            DeployableKind::Directory
        } else {
            DeployableKind::War
        }
    }

    /// 计算实际的热部署开关。
    ///
    /// 显式配置优先；未配置时目录为 true，war 为 false。
    pub fn is_reloadable(&self) -> bool {
        self.reloadable
            .unwrap_or_else(|| matches!(self.kind(), DeployableKind::Directory))
    }

    /// 创建子项，context_path 缺省为斜杠加名称。
    pub fn new(name: String, doc_base: PathBuf) -> Self {
        let context_path = format!("/{name}");
        Self {
            name,
            doc_base,
            context_path,
            reloadable: None,
        }
    }
}

/// 从任意路径推断部署单元类型。
pub fn kind_of(path: &Path) -> DeployableKind {
    if path.is_dir() {
        DeployableKind::Directory
    } else {
        DeployableKind::War
    }
}

/// 项目：一组子项及运行时覆盖配置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// 项目名称，全局唯一。
    pub name: String,
    /// 是否启用，禁用后不参与运行。
    pub enabled: bool,
    /// 项目下的子项列表。
    pub items: Vec<Item>,
    /// 项目级运行时覆盖。
    pub runtime_override: RuntimeOverride,
}

impl Project {
    /// 创建空项目，默认启用。
    pub fn new(name: String) -> Self {
        Self {
            name,
            enabled: true,
            items: Vec::new(),
            runtime_override: RuntimeOverride::default(),
        }
    }
}
