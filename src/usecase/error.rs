//! 用例错误类型。

use std::path::PathBuf;

/// 用例执行错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsecaseError {
    /// 配置加载或保存失败。
    Config(String),
    /// 资源不存在。
    NotFound(String),
    /// 资源已存在。
    AlreadyExists(String),
    /// 参数无效。
    Invalid(String),
    /// 外部命令执行失败。
    External(String),
    /// 文件不存在。
    MissingFile(PathBuf),
}

impl std::fmt::Display for UsecaseError {
    /// 输出人类可读的错误描述。
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Config(message) => write!(f, "配置错误: {message}"),
            Self::NotFound(name) => write!(f, "资源不存在: {name}"),
            Self::AlreadyExists(name) => write!(f, "资源已存在: {name}"),
            Self::Invalid(message) => write!(f, "参数无效: {message}"),
            Self::External(message) => write!(f, "外部命令失败: {message}"),
            Self::MissingFile(path) => write!(f, "文件不存在: {}", path.display()),
        }
    }
}

impl std::error::Error for UsecaseError {}
