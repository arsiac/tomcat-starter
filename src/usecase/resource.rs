//! JDK 与 Tomcat 资源用例。

use std::fs;

use serde::Serialize;

use crate::infra::config::{JdkEntry, RegistryConfig, TomcatEntry};
use crate::infra::registry::{detect_jdks, detect_tomcats};
use crate::infra::config::ConfigRepo;

use super::error::UsecaseError;

/// 列出已注册 JDK。
pub fn list_jdks(repo: &ConfigRepo) -> Vec<JdkEntry> {
    repo.registry.jdk.clone()
}

/// 列出已注册 Tomcat。
pub fn list_tomcats(repo: &ConfigRepo) -> Vec<TomcatEntry> {
    repo.registry.tomcat.clone()
}

/// 注册 JDK，校验安装完整性并探测版本。
pub fn add_jdk(repo: &mut ConfigRepo, mut entry: JdkEntry) -> Result<(), UsecaseError> {
    if repo.registry.jdk.iter().any(|jdk| jdk.name == entry.name) {
        return Err(UsecaseError::AlreadyExists(entry.name));
    }
    if !entry.path.exists() {
        return Err(UsecaseError::MissingFile(entry.path));
    }
    crate::infra::registry::validate_jdk(&entry.path).map_err(UsecaseError::Invalid)?;
    if entry.version.is_none() {
        entry.version = crate::infra::registry::detect_java_version(&entry.path);
    }
    if entry.arch.is_none() {
        entry.arch = crate::infra::registry::detect_arch(&entry.path);
    }
    repo.registry.jdk.push(entry);
    Ok(())
}

/// 注册 Tomcat，校验安装完整性并探测版本。
pub fn add_tomcat(repo: &mut ConfigRepo, mut entry: TomcatEntry) -> Result<(), UsecaseError> {
    if repo.registry.tomcat.iter().any(|tomcat| tomcat.name == entry.name) {
        return Err(UsecaseError::AlreadyExists(entry.name));
    }
    if !entry.path.exists() {
        return Err(UsecaseError::MissingFile(entry.path));
    }
    crate::infra::registry::validate_tomcat(&entry.path).map_err(UsecaseError::Invalid)?;
    if entry.version.is_none() {
        entry.version = crate::infra::registry::detect_tomcat_version(&entry.path);
    }
    repo.registry.tomcat.push(entry);
    Ok(())
}

/// 删除 JDK。
pub fn remove_jdk(repo: &mut ConfigRepo, name: &str) -> Result<(), UsecaseError> {
    let before = repo.registry.jdk.len();
    repo.registry.jdk.retain(|jdk| jdk.name != name);
    if repo.registry.jdk.len() == before {
        return Err(UsecaseError::NotFound(name.into()));
    }
    if repo.global.default.jdk.as_deref() == Some(name) {
        repo.global.default.jdk = None;
    }
    Ok(())
}

/// 删除 Tomcat。
pub fn remove_tomcat(repo: &mut ConfigRepo, name: &str) -> Result<(), UsecaseError> {
    let before = repo.registry.tomcat.len();
    repo.registry.tomcat.retain(|tomcat| tomcat.name != name);
    if repo.registry.tomcat.len() == before {
        return Err(UsecaseError::NotFound(name.into()));
    }
    if repo.global.default.tomcat.as_deref() == Some(name) {
        repo.global.default.tomcat = None;
    }
    Ok(())
}

/// 设置全局默认 JDK。
pub fn default_jdk(repo: &mut ConfigRepo, name: &str) -> Result<(), UsecaseError> {
    if !repo.registry.jdk.iter().any(|jdk| jdk.name == name) {
        return Err(UsecaseError::NotFound(name.into()));
    }
    repo.global.default.jdk = Some(name.into());
    Ok(())
}

/// 设置全局默认 Tomcat。
pub fn default_tomcat(repo: &mut ConfigRepo, name: &str) -> Result<(), UsecaseError> {
    if !repo.registry.tomcat.iter().any(|tomcat| tomcat.name == name) {
        return Err(UsecaseError::NotFound(name.into()));
    }
    repo.global.default.tomcat = Some(name.into());
    Ok(())
}

/// 将 JDK 绑定到项目。
pub fn bind_jdk(repo: &mut ConfigRepo, name: &str, project: &str) -> Result<(), UsecaseError> {
    if !repo.registry.jdk.iter().any(|jdk| jdk.name == name) {
        return Err(UsecaseError::NotFound(name.into()));
    }
    let (file_index, entry_index) = crate::infra::config::locate_project(repo, project)
        .ok_or_else(|| UsecaseError::NotFound(project.into()))?;
    repo.project_files[file_index].1[entry_index].jdk = Some(name.into());
    if let Some(entry) = repo.projects.iter_mut().find(|entry| entry.name == project) {
        entry.jdk = Some(name.into());
    }
    Ok(())
}

/// 将 Tomcat 绑定到项目。
pub fn bind_tomcat(repo: &mut ConfigRepo, name: &str, project: &str) -> Result<(), UsecaseError> {
    if !repo.registry.tomcat.iter().any(|tomcat| tomcat.name == name) {
        return Err(UsecaseError::NotFound(name.into()));
    }
    let (file_index, entry_index) = crate::infra::config::locate_project(repo, project)
        .ok_or_else(|| UsecaseError::NotFound(project.into()))?;
    repo.project_files[file_index].1[entry_index].tomcat = Some(name.into());
    if let Some(entry) = repo.projects.iter_mut().find(|entry| entry.name == project) {
        entry.tomcat = Some(name.into());
    }
    Ok(())
}

/// 探测本机 JDK。
pub fn detect_jdks_usecase() -> Vec<JdkEntry> {
    detect_jdks()
}

/// 探测本机 Tomcat。
pub fn detect_tomcats_usecase() -> Vec<TomcatEntry> {
    detect_tomcats()
}

/// 返回 JDK 详情。
pub fn jdk_info(repo: &ConfigRepo, name: &str) -> Result<JdkEntry, UsecaseError> {
    repo.registry
        .jdk
        .iter()
        .find(|jdk| jdk.name == name)
        .cloned()
        .ok_or_else(|| UsecaseError::NotFound(name.into()))
}

/// 返回 Tomcat 详情。
pub fn list_tomcat_info(repo: &ConfigRepo, name: &str) -> Result<TomcatEntry, UsecaseError> {
    repo.registry
        .tomcat
        .iter()
        .find(|tomcat| tomcat.name == name)
        .cloned()
        .ok_or_else(|| UsecaseError::NotFound(name.into()))
}

/// Tomcat 端口占位信息。
#[derive(Debug, Clone, Serialize)]
pub struct PortInfo {
    /// 端口类型。
    pub kind: String,
    /// 端口号。
    pub port: u16,
}

/// 读取 Tomcat 的 server.xml 并列出当前端口占位。
pub fn tomcat_ports(repo: &ConfigRepo, name: &str) -> Result<Vec<PortInfo>, UsecaseError> {
    let tomcat = repo
        .registry
        .tomcat
        .iter()
        .find(|tomcat| tomcat.name == name)
        .ok_or_else(|| UsecaseError::NotFound(name.into()))?;
    let path = tomcat.path.join("conf/server.xml");
    let content = fs::read_to_string(&path).map_err(|_| UsecaseError::MissingFile(path))?;
    Ok(extract_ports(&content))
}

/// 从 server.xml 文本中提取 Server 与 Connector 端口。
fn extract_ports(xml: &str) -> Vec<PortInfo> {
    let mut result = Vec::new();
    for line in xml.lines() {
        let text = line.trim();
        if text.starts_with("<Server")
            && let Some(port) = extract_port_attr(text)
        {
            result.push(PortInfo {
                kind: "Server".into(),
                port,
            });
        }
        if text.starts_with("<Connector")
            && let Some(port) = extract_port_attr(text)
        {
            let kind = if text.contains("AJP") { "AJP" } else { "HTTP" };
            result.push(PortInfo {
                kind: kind.into(),
                port,
            });
        }
    }
    result
}

/// 从标签文本中提取 port 属性。
fn extract_port_attr(text: &str) -> Option<u16> {
    for quote in ['"', '\''] {
        let marker = format!("port={quote}");
        if let Some(start) = text.find(&marker) {
            let rest = &text[start + marker.len()..];
            let end = rest.find(quote)?;
            return rest[..end].parse().ok();
        }
    }
    None
}

/// 覆盖注册表配置。
pub fn replace_registry(repo: &mut ConfigRepo, registry: RegistryConfig) {
    crate::infra::config::replace_registry(repo, registry);
}
