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
    /// JVM 参数覆盖。
    pub jvm_opts: Option<String>,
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

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// 验证子项默认 context_path 由名称派生。
    #[test]
    fn item_defaults_context_path() {
        let item = Item::new("web".into(), PathBuf::from("/tmp/web.war"));
        assert_eq!(item.context_path, "/web");
        assert!(item.reloadable.is_none());
    }

    /// 验证目录 doc_base 默认开启热部署，war 默认关闭。
    #[test]
    fn reloadable_inferred_from_kind() {
        let dir = std::env::temp_dir().join(format!("tms-domain-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("目录应可创建");
        let war_item = Item::new("war".into(), PathBuf::from("/tmp/nonexistent.war"));
        let dir_item = Item::new("dir".into(), dir.clone());
        assert_eq!(war_item.kind(), DeployableKind::War);
        assert!(!war_item.is_reloadable());
        assert_eq!(dir_item.kind(), DeployableKind::Directory);
        assert!(dir_item.is_reloadable());
        fs::remove_dir_all(dir).ok();
    }

    /// 验证显式 reloadable 配置优先于类型推断。
    #[test]
    fn explicit_reloadable_overrides_inference() {
        let item = Item {
            name: "war".into(),
            doc_base: PathBuf::from("/tmp/nonexistent.war"),
            context_path: "/war".into(),
            reloadable: Some(true),
        };
        assert!(item.is_reloadable());
    }
}
