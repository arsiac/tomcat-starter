//! 项目与子项用例。

use std::path::PathBuf;

use crate::infra::config::{
    locate_project, remove_project as store_remove_project, upsert_project, ConfigRepo, ItemEntry,
    PortConfig, ProjectEntry,
};

use super::error::UsecaseError;

/// 列出全部项目。
pub fn list_projects(repo: &ConfigRepo) -> Vec<ProjectEntry> {
    repo.projects.clone()
}

/// 列出指定项目的子项。
pub fn list_items(repo: &ConfigRepo, project: &str) -> Result<Vec<ItemEntry>, UsecaseError> {
    repo.projects
        .iter()
        .find(|entry| entry.name == project)
        .map(|entry| entry.items.clone())
        .ok_or_else(|| UsecaseError::NotFound(project.into()))
}

/// 添加项目。
pub fn add_project(
    repo: &mut ConfigRepo,
    name: String,
    ports: Option<PortConfig>,
) -> Result<(), UsecaseError> {
    if repo.projects.iter().any(|entry| entry.name == name) {
        return Err(UsecaseError::AlreadyExists(name));
    }
    upsert_project(
        repo,
        ProjectEntry {
            name,
            enabled: true,
            jdk: None,
            tomcat: None,
            ports,
            jvm_opts: None,
            items: Vec::new(),
        },
    );
    Ok(())
}

/// 删除项目。
pub fn remove_project(repo: &mut ConfigRepo, name: &str) -> Result<(), UsecaseError> {
    if store_remove_project(repo, name) {
        Ok(())
    } else {
        Err(UsecaseError::NotFound(name.into()))
    }
}

/// 显示项目详情。
pub fn show_project(repo: &ConfigRepo, name: &str) -> Result<ProjectEntry, UsecaseError> {
    repo.projects
        .iter()
        .find(|entry| entry.name == name)
        .cloned()
        .ok_or_else(|| UsecaseError::NotFound(name.into()))
}

/// 返回项目配置文件路径，供编辑器打开。
pub fn edit_project(repo: &ConfigRepo, name: &str) -> Result<PathBuf, UsecaseError> {
    locate_project(repo, name)
        .map(|(index, _)| repo.project_files[index].0.clone())
        .ok_or_else(|| UsecaseError::NotFound(name.into()))
}

/// 启用项目。
pub fn enable_project(repo: &mut ConfigRepo, name: &str) -> Result<(), UsecaseError> {
    set_enabled(repo, name, true)
}

/// 禁用项目。
pub fn disable_project(repo: &mut ConfigRepo, name: &str) -> Result<(), UsecaseError> {
    set_enabled(repo, name, false)
}

/// 设置项目启用状态。
fn set_enabled(repo: &mut ConfigRepo, name: &str, enabled: bool) -> Result<(), UsecaseError> {
    let (file_index, entry_index) =
        locate_project(repo, name).ok_or_else(|| UsecaseError::NotFound(name.into()))?;
    repo.project_files[file_index].1[entry_index].enabled = enabled;
    if let Some(entry) = repo.projects.iter_mut().find(|entry| entry.name == name) {
        entry.enabled = enabled;
    }
    Ok(())
}

/// 添加子项，校验部署源与 context-path。
pub fn add_item(
    repo: &mut ConfigRepo,
    project: &str,
    item: ItemEntry,
) -> Result<(), UsecaseError> {
    validate_doc_base(&item)?;
    let context_path = item.context_path.as_deref().unwrap_or("");
    if !context_path.is_empty() && !valid_context_path(context_path) {
        return Err(UsecaseError::Invalid(format!(
            "context-path 不合法: {context_path}（须以 / 开头且不含空白）"
        )));
    }

    let (file_index, entry_index) =
        locate_project(repo, project).ok_or_else(|| UsecaseError::NotFound(project.into()))?;
    let entries = &mut repo.project_files[file_index].1;
    if entries[entry_index].items.iter().any(|i| i.name == item.name) {
        return Err(UsecaseError::AlreadyExists(item.name));
    }
    let effective = if context_path.is_empty() {
        format!("/{}", item.name)
    } else {
        context_path.to_string()
    };
    if entries[entry_index]
        .items
        .iter()
        .any(|i| i.context_path.as_deref().unwrap_or("") == effective)
    {
        return Err(UsecaseError::Invalid(format!(
            "context-path 已存在: {effective}"
        )));
    }

    entries[entry_index].items.push(item.clone());
    if let Some(entry) = repo.projects.iter_mut().find(|entry| entry.name == project) {
        entry.items.push(item);
    }
    Ok(())
}

/// 校验 context-path 格式。
fn valid_context_path(path: &str) -> bool {
    path.starts_with('/') && !path.chars().any(char::is_whitespace)
}

/// 校验部署源存在且可识别。
fn validate_doc_base(item: &ItemEntry) -> Result<(), UsecaseError> {
    if !item.doc_base.exists() {
        return Err(UsecaseError::MissingFile(item.doc_base.clone()));
    }
    if item.doc_base.is_dir() {
        if !item.doc_base.join("WEB-INF/web.xml").is_file() {
            return Err(UsecaseError::Invalid(format!(
                "目录部署源缺少 WEB-INF/web.xml: {}",
                item.doc_base.display()
            )));
        }
    } else if item.doc_base.extension().is_none_or(|ext| ext != "war") {
        return Err(UsecaseError::Invalid(format!(
            "部署源既不是目录也不是 war: {}",
            item.doc_base.display()
        )));
    }
    Ok(())
}

/// 删除子项。
pub fn remove_item(repo: &mut ConfigRepo, project: &str, name: &str) -> Result<(), UsecaseError> {
    let (file_index, entry_index) =
        locate_project(repo, project).ok_or_else(|| UsecaseError::NotFound(project.into()))?;
    let entries = &mut repo.project_files[file_index].1;
    let before = entries[entry_index].items.len();
    entries[entry_index].items.retain(|item| item.name != name);
    if entries[entry_index].items.len() == before {
        return Err(UsecaseError::NotFound(name.into()));
    }
    if let Some(entry) = repo.projects.iter_mut().find(|entry| entry.name == project) {
        entry.items.retain(|item| item.name != name);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::config::{ConfigSource, load};
    use std::fs;

    /// 验证添加项目时写入项目级端口，未指定的端口保持未配置。
    #[test]
    fn add_project_persists_ports() {
        let dir = std::env::temp_dir().join(format!("tms-add-ports-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("临时目录应可创建");
        let source = ConfigSource::from_dir(dir.clone());
        let mut repo = load(&source).expect("配置应可加载");
        add_project(
            &mut repo,
            "demo".into(),
            Some(PortConfig {
                http: Some(18080),
                ..Default::default()
            }),
        )
        .expect("项目应可添加");
        let ports = repo.projects[0]
            .ports
            .as_ref()
            .expect("项目端口应已写入");
        assert_eq!(ports.http, Some(18080));
        assert_eq!(ports.server, None);
        assert_eq!(ports.jpda, None);
        fs::remove_dir_all(dir).ok();
    }
}
