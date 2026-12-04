//! 项目与子项用例。

use std::path::PathBuf;

use crate::infra::config::{
    locate_project, remove_project as store_remove_project, upsert_project, ConfigRepo, ItemEntry,
    ProjectEntry,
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
pub fn add_project(repo: &mut ConfigRepo, name: String) -> Result<(), UsecaseError> {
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
            ports: None,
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

/// 添加子项。
pub fn add_item(
    repo: &mut ConfigRepo,
    project: &str,
    item: ItemEntry,
) -> Result<(), UsecaseError> {
    let (file_index, entry_index) =
        locate_project(repo, project).ok_or_else(|| UsecaseError::NotFound(project.into()))?;
    let entries = &mut repo.project_files[file_index].1;
    if entries[entry_index].items.iter().any(|i| i.name == item.name) {
        return Err(UsecaseError::AlreadyExists(item.name));
    }
    entries[entry_index].items.push(item.clone());
    if let Some(entry) = repo.projects.iter_mut().find(|entry| entry.name == project) {
        entry.items.push(item);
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
