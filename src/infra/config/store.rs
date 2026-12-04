//! 配置写回与项目定位。

use std::fs;
use std::path::Path;

use super::error::ConfigError;
use super::loader::ConfigRepo;
use super::model::{GlobalConfig, ProjectEntry, ProjectsConfig, RegistryConfig};

/// 保存全局配置。
pub fn save_global(repo: &ConfigRepo) -> Result<(), ConfigError> {
    save_toml(&repo.global, &repo.source.global)
}

/// 保存运行时注册表。
pub fn save_registry(repo: &ConfigRepo) -> Result<(), ConfigError> {
    save_toml(&repo.registry, &repo.source.registry)
}

/// 保存项目配置，按原文件分组写回。
pub fn save_projects(repo: &ConfigRepo) -> Result<(), ConfigError> {
    for (path, entries) in &repo.project_files {
        save_toml(
            &ProjectsConfig {
                projects: entries.clone(),
            },
            path,
        )?;
    }
    Ok(())
}

/// 定位项目所在文件与索引。
pub fn locate_project(repo: &ConfigRepo, name: &str) -> Option<(usize, usize)> {
    for (file_index, (_, entries)) in repo.project_files.iter().enumerate() {
        if let Some(entry_index) = entries.iter().position(|entry| entry.name == name) {
            return Some((file_index, entry_index));
        }
    }
    None
}

/// 从全部项目文件中删除指定项目。
pub fn remove_project(repo: &mut ConfigRepo, name: &str) -> bool {
    let mut removed = false;
    for (_, entries) in &mut repo.project_files {
        let before = entries.len();
        entries.retain(|entry| entry.name != name);
        removed |= entries.len() != before;
    }
    repo.projects.retain(|entry| entry.name != name);
    removed
}

/// 新增或替换项目，写回其原文件。
pub fn upsert_project(repo: &mut ConfigRepo, project: ProjectEntry) {
    if let Some((file_index, entry_index)) = locate_project(repo, &project.name) {
        repo.project_files[file_index].1[entry_index] = project.clone();
        if let Some(existing) = repo.projects.iter_mut().find(|entry| entry.name == project.name) {
            *existing = project;
        }
    } else {
        repo.project_files[0].1.push(project.clone());
        repo.projects.push(project);
    }
}

/// 将配置结构序列化为 TOML 并写入文件。
fn save_toml<T: serde::Serialize>(value: &T, path: &Path) -> Result<(), ConfigError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| ConfigError::Read {
            path: parent.to_path_buf(),
            message: e.to_string(),
        })?;
    }
    let content = toml::to_string_pretty(value).map_err(|e| ConfigError::Parse {
        path: path.to_path_buf(),
        message: e.to_string(),
    })?;
    fs::write(path, content).map_err(|e| ConfigError::Read {
        path: path.to_path_buf(),
        message: e.to_string(),
    })
}

/// 用新配置覆盖全局配置对象。
pub fn replace_global(repo: &mut ConfigRepo, global: GlobalConfig) {
    repo.global = global;
}

/// 用新注册表覆盖现有注册表。
pub fn replace_registry(repo: &mut ConfigRepo, registry: RegistryConfig) {
    repo.registry = registry;
}
