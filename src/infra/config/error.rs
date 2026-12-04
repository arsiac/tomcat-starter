//! 配置错误类型。

use std::path::PathBuf;

/// 配置加载与解析错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// 配置文件不存在。
    MissingFile(PathBuf),
    /// 配置文件解析失败。
    Parse {
        /// 出错的文件路径。
        path: PathBuf,
        /// 错误详情。
        message: String,
    },
    /// 配置文件读取失败。
    Read {
        /// 出错的文件路径。
        path: PathBuf,
        /// 错误详情。
        message: String,
    },
    /// 配置目录不可确定。
    NoConfigDir,
    /// 运行时资源无法解析。
    UnresolvedResource(String),
}

impl std::fmt::Display for ConfigError {
    /// 输出人类可读的错误描述。
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingFile(path) => write!(f, "配置文件不存在: {}", path.display()),
            Self::Parse { path, message } => {
                write!(f, "配置文件解析失败 {}: {}", path.display(), message)
            }
            Self::Read { path, message } => {
                write!(f, "配置文件读取失败 {}: {}", path.display(), message)
            }
            Self::NoConfigDir => write!(f, "无法确定配置目录"),
            Self::UnresolvedResource(name) => write!(f, "无法解析运行时资源: {name}"),
        }
    }
}

impl std::error::Error for ConfigError {}
