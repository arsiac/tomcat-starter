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
    /// 生成实例标识，由项目名与选中子项集合派生。
    pub fn instance_id(&self) -> String {
        let items: Vec<String> = self.items.iter().map(|item| item.name.clone()).collect();
        instance_id(&self.project.name, &items)
    }
}

/// 由项目名与选中的子项名派生实例标识。
///
/// 子项名排序后逐项附加空字节做 FNV-1a 64 位哈希，取 12 位十六进制。
/// 同一项目的不同子项集合因此得到彼此独立的缓存目录。
pub fn instance_id(project: &str, items: &[String]) -> String {
    let mut names: Vec<&str> = items.iter().map(String::as_str).collect();
    names.sort_unstable();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for name in names {
        for byte in name.bytes().chain(std::iter::once(0)) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    let hash = hash & 0x0000_ffff_ffff_ffff;
    format!("{project}-{hash:012x}")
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

#[cfg(test)]
mod tests {
    use super::*;

    /// 验证实例 ID 与子项顺序无关且格式稳定。
    #[test]
    fn instance_id_is_stable_and_order_independent() {
        let first = instance_id("p001", &["a".into(), "b".into()]);
        let second = instance_id("p001", &["b".into(), "a".into()]);
        assert_eq!(first, second);
        let suffix = first.strip_prefix("p001-").expect("实例 ID 应带项目前缀");
        assert_eq!(suffix.len(), 12);
        assert!(suffix.chars().all(|char| char.is_ascii_hexdigit()));
    }

    /// 验证不同子项集合得到不同实例 ID。
    #[test]
    fn instance_id_differs_by_item_set() {
        let a = instance_id("p001", &["a".into()]);
        let b = instance_id("p001", &["b".into()]);
        let all = instance_id("p001", &["a".into(), "b".into()]);
        assert_ne!(a, b);
        assert_ne!(a, all);
        assert_ne!(b, all);
    }
}
