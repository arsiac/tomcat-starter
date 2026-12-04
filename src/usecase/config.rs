//! 配置用例。

use std::path::PathBuf;

use crate::infra::config::{sample, validate, ConfigIssue, ConfigRepo, ConfigSource};

/// 返回当前生效的配置文件路径。
pub fn config_path(source: &ConfigSource) -> PathBuf {
    source.global.clone()
}

/// 返回由配置结构生成的示例配置文本。
pub fn config_sample() -> String {
    sample()
}

/// 校验配置并返回问题列表。
pub fn validate_config(repo: &ConfigRepo) -> Vec<ConfigIssue> {
    validate(repo)
}

/// 返回标注来源的全局配置摘要。
pub fn show_config(repo: &ConfigRepo) -> ConfigSummary {
    ConfigSummary {
        global: repo.global.clone(),
        path: repo.source.global.clone(),
    }
}

/// 配置摘要。
#[derive(Debug, Clone, serde::Serialize)]
pub struct ConfigSummary {
    /// 配置文件路径。
    pub path: PathBuf,
    /// 全局配置内容。
    pub global: crate::infra::config::GlobalConfig,
}
