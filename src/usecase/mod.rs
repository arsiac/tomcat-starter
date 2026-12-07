//! 用例层：编排领域对象与基础设施。

pub mod config;
pub mod error;
pub mod instance;
pub mod observe;
pub mod project;
pub mod resource;
pub mod run;

pub use config::{config_path, config_sample, show_config, validate_config};
pub use error::UsecaseError;
pub use project::{
    add_item, add_project, disable_project, edit_project, enable_project, list_items,
    list_projects, remove_item, remove_project, rename_project, show_project,
};
pub use resource::{
    add_jdk, add_tomcat, bind_jdk, bind_tomcat, default_jdk, default_tomcat, detect_jdks_usecase,
    detect_tomcats_usecase, jdk_info, list_jdks, list_tomcats, list_tomcat_info, remove_jdk,
    remove_tomcat, tomcat_ports, PortInfo,
};
pub use instance::{
    find_instance, list_instances, resolve_targets, stop, InstanceTarget, InstanceView, PortView,
};
pub use observe::{clean, doctor, logs, CheckResult, CleanResult};
pub use run::{build_contexts, execute, resolve, to_view, RunPlanView, RunRequest};
