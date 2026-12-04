//! 配置加载、合并、校验与示例输出。

mod error;
mod loader;
mod model;
mod sample;
mod validate;

pub use error::ConfigError;
pub use loader::{load, ConfigRepo, ConfigSource};
pub use model::{
    CliSection, DefaultSection, GlobalConfig, ItemEntry, JdkEntry, LogConfig, PortConfig,
    ProjectEntry, RegistryConfig, RunSection, TomcatEntry,
};
pub use sample::sample;
pub use validate::{validate, ConfigIssue};
