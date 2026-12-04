//! 配置与缓存目录约定。
//!
//! release 构建使用 dirs 提供的 XDG 目录；
//! debug 构建使用项目根目录下的 .dev，便于开发且避免污染用户目录。

use std::path::PathBuf;

use super::config::ConfigError;

/// 返回配置目录。
pub fn config_dir() -> Result<PathBuf, ConfigError> {
    if cfg!(debug_assertions) {
        Ok(PathBuf::from(".dev/config"))
    } else {
        dirs::config_dir()
            .map(|dir| dir.join("tms"))
            .ok_or(ConfigError::NoConfigDir)
    }
}

/// 返回缓存目录，作为 CATALINA_BASE 的父目录。
pub fn cache_dir() -> Result<PathBuf, ConfigError> {
    if cfg!(debug_assertions) {
        Ok(PathBuf::from(".dev/cache"))
    } else {
        dirs::cache_dir()
            .map(|dir| dir.join("tms"))
            .ok_or(ConfigError::NoConfigDir)
    }
}
