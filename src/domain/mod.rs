//! 领域模型：项目的核心概念与不变量。

pub mod instance;
pub mod project;
pub mod resource;
pub mod run;
pub mod runtime;

pub use instance::{Instance, InstanceStatus};
pub use project::{DeployableKind, Item, Project, RuntimeOverride};
pub use resource::{Jdk, Tomcat};
pub use run::{Context, RunMode, RunOptions, RunPlan, instance_id};
pub use runtime::{PortSet, Runtime};
