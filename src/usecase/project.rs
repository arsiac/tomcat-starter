//! 项目与子项用例。

use std::fs;
use std::path::PathBuf;

use crate::domain::instance_id;
use crate::infra::config::{
    locate_project, remove_project as store_remove_project, upsert_project, ConfigRepo, ItemEntry,
    PortConfig, ProjectEntry,
};
use crate::infra::{process, workspace};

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

/// 重命名项目并迁移缓存工作区。
pub fn rename_project(repo: &mut ConfigRepo, old: &str, new: &str) -> Result<(), UsecaseError> {
    if !valid_project_name(new) {
        return Err(UsecaseError::Invalid(format!(
            "项目名不合法: {new}（不能为空、含空白或路径分隔符）"
        )));
    }
    let (file_index, entry_index) =
        locate_project(repo, old).ok_or_else(|| UsecaseError::NotFound(old.into()))?;
    if repo.projects.iter().any(|entry| entry.name == new) {
        return Err(UsecaseError::AlreadyExists(new.into()));
    }

    let instances = workspace::scan_instances()
        .map_err(|error| UsecaseError::Config(error.to_string()))?
        .into_iter()
        .filter(|(_, state)| state.project == old)
        .map(|(id, state)| {
            let path = workspace::workspace_dir(&id)
                .map_err(|error| UsecaseError::Config(error.to_string()))?;
            Ok((state, path))
        })
        .collect::<Result<Vec<_>, UsecaseError>>()?;
    for (state, _) in &instances {
        if state.pid.is_some_and(process::alive) {
            return Err(UsecaseError::Invalid(format!(
                "项目 {old} 仍在运行，请先停止"
            )));
        }
    }

    let mut moves = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (state, path) in instances {
        let id = instance_id(new, &state.items);
        let target = workspace::workspace_dir(&id)
            .map_err(|error| UsecaseError::Config(error.to_string()))?;
        if !seen.insert(target.clone()) || (target.exists() && target != path) {
            return Err(UsecaseError::AlreadyExists(format!(
                "目标工作区已存在: {}",
                target.display()
            )));
        }
        moves.push((path, target, id));
    }

    repo.project_files[file_index].1[entry_index].name = new.to_string();
    if let Some(entry) = repo.projects.iter_mut().find(|entry| entry.name == old) {
        entry.name = new.to_string();
    }

    for (source, target, id) in moves {
        if !source.exists() || source == target {
            continue;
        }
        fs::rename(&source, &target)
            .map_err(|error| UsecaseError::Config(error.to_string()))?;
        if let Some(mut state) = workspace::read_instance(&target)
            .map_err(|error| UsecaseError::Config(error.to_string()))?
        {
            state.project = new.to_string();
            state.instance = id;
            workspace::save_state(&target, &state)
                .map_err(|error| UsecaseError::Config(error.to_string()))?;
        }
    }
    Ok(())
}

/// 校验项目名可安全用作缓存目录名。
fn valid_project_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name
            .chars()
            .any(|char| char.is_whitespace() || char == '/' || char == '\\')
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

    /// 创建隔离的临时配置仓库。
    fn temp_repo(label: &str) -> (std::path::PathBuf, ConfigRepo) {
        let dir = std::env::temp_dir().join(format!("tms-project-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("临时目录应可创建");
        let repo = load(&ConfigSource::from_dir(dir.clone())).expect("配置应可加载");
        (dir, repo)
    }

    /// 构造测试用实例状态文件。
    fn instance_toml(project: &str, pid: u32) -> String {
        format!(
            "pid = {pid}\nproject = \"{project}\"\nitems = []\nmode = \"normal\"\nbackground = false\nstarted_at = 0\nstatus = \"stopped\"\n\n[ports]\nhttp = 8080\nserver = 8005\njpda = 8000\n"
        )
    }

    /// 验证重命名同时更新两处配置且保留原有字段。
    #[test]
    fn rename_project_updates_config() {
        let (dir, mut repo) = temp_repo("rename-config");
        let old = format!("tms-rename-old-{}", std::process::id());
        let new = format!("tms-rename-new-{}", std::process::id());
        add_project(
            &mut repo,
            old.clone(),
            Some(PortConfig {
                http: Some(18080),
                ..Default::default()
            }),
        )
        .expect("项目应可添加");
        rename_project(&mut repo, &old, &new).expect("项目应可重命名");
        assert_eq!(repo.projects.len(), 1);
        assert_eq!(repo.projects[0].name, new);
        assert_eq!(repo.project_files[0].1[0].name, new);
        assert_eq!(repo.projects[0].ports.as_ref().unwrap().http, Some(18080));
        assert!(repo.projects.iter().all(|entry| entry.name != old));
        fs::remove_dir_all(dir).ok();
    }

    /// 验证重名、非法名与不存在的原项目被拒绝。
    #[test]
    fn rename_project_rejects_invalid_input() {
        let (dir, mut repo) = temp_repo("rename-invalid");
        add_project(&mut repo, "one".into(), None).expect("项目应可添加");
        add_project(&mut repo, "two".into(), None).expect("项目应可添加");
        assert!(matches!(
            rename_project(&mut repo, "one", "two"),
            Err(UsecaseError::AlreadyExists(_))
        ));
        assert!(matches!(
            rename_project(&mut repo, "one", "../bad"),
            Err(UsecaseError::Invalid(_))
        ));
        assert!(matches!(
            rename_project(&mut repo, "missing", "three"),
            Err(UsecaseError::NotFound(_))
        ));
        fs::remove_dir_all(dir).ok();
    }

    /// 验证工作区目录与实例状态随重命名迁移。
    #[test]
    fn rename_project_migrates_workspace() {
        let (dir, mut repo) = temp_repo("rename-workspace");
        let old = format!("tms-rename-ws-old-{}", std::process::id());
        let new = format!("tms-rename-ws-new-{}", std::process::id());
        add_project(&mut repo, old.clone(), None).expect("项目应可添加");
        let old_workspace = workspace::workspace_dir(&old).expect("工作区路径应可确定");
        let expected_id = instance_id(&new, &[]);
        let new_workspace = workspace::workspace_dir(&expected_id).expect("工作区路径应可确定");
        let _ = fs::remove_dir_all(&old_workspace);
        let _ = fs::remove_dir_all(&new_workspace);
        fs::create_dir_all(&old_workspace).expect("工作区应可创建");
        fs::write(
            old_workspace.join("instance.toml"),
            instance_toml(&old, 0),
        )
        .expect("实例状态应可写入");

        rename_project(&mut repo, &old, &new).expect("项目应可重命名");
        assert!(!old_workspace.exists());
        assert!(new_workspace.exists());
        let state = workspace::read_instance(&new_workspace)
            .expect("状态应可读")
            .expect("状态应存在");
        assert_eq!(state.project, new);
        assert_eq!(state.instance, expected_id);
        fs::remove_dir_all(&new_workspace).ok();
        fs::remove_dir_all(dir).ok();
    }

    /// 验证重命名迁移同一项目的多个哈希工作区。
    #[test]
    fn rename_project_migrates_multiple_workspaces() {
        let (dir, mut repo) = temp_repo("rename-multi");
        let old = format!("tms-rename-multi-old-{}", std::process::id());
        let new = format!("tms-rename-multi-new-{}", std::process::id());
        add_project(&mut repo, old.clone(), None).expect("项目应可添加");
        let item_sets: [&[&str]; 2] = [&["a"], &["b"]];
        let mut old_workspaces = Vec::new();
        let mut new_workspaces = Vec::new();
        for items in item_sets {
            let names: Vec<String> = items.iter().map(|item| (*item).to_string()).collect();
            let id = instance_id(&old, &names);
            let workspace = workspace::workspace_dir(&id).expect("工作区路径应可确定");
            let _ = fs::remove_dir_all(&workspace);
            fs::create_dir_all(&workspace).expect("工作区应可创建");
            let mut content = instance_toml(&old, 0);
            content = content.replace("items = []", &format!("items = [\"{}\"]", items[0]));
            fs::write(workspace.join("instance.toml"), content).expect("状态应可写入");
            old_workspaces.push(workspace);

            let target = instance_id(&new, &names);
            new_workspaces.push(workspace::workspace_dir(&target).expect("目标路径应可确定"));
        }

        rename_project(&mut repo, &old, &new).expect("项目应可重命名");
        for workspace in &old_workspaces {
            assert!(!workspace.exists());
        }
        for (index, workspace) in new_workspaces.iter().enumerate() {
            assert!(workspace.exists());
            let state = workspace::read_instance(workspace)
                .expect("状态应可读")
                .expect("状态应存在");
            assert_eq!(state.project, new);
            assert_eq!(state.items, vec![item_sets[index][0]]);
        }
        for workspace in new_workspaces.iter().chain(old_workspaces.iter()) {
            fs::remove_dir_all(workspace).ok();
        }
        fs::remove_dir_all(dir).ok();
    }

    /// 验证运行中的项目不可重命名。
    #[test]
    fn rename_project_rejects_running_instance() {
        let (dir, mut repo) = temp_repo("rename-running");
        let old = format!("tms-rename-running-{}", std::process::id());
        let new = format!("tms-rename-target-{}", std::process::id());
        add_project(&mut repo, old.clone(), None).expect("项目应可添加");
        let old_workspace = workspace::workspace_dir(&old).expect("工作区路径应可确定");
        let _ = fs::remove_dir_all(&old_workspace);
        fs::create_dir_all(&old_workspace).expect("工作区应可创建");
        fs::write(
            old_workspace.join("instance.toml"),
            instance_toml(&old, std::process::id()),
        )
        .expect("实例状态应可写入");

        assert!(matches!(
            rename_project(&mut repo, &old, &new),
            Err(UsecaseError::Invalid(_))
        ));
        fs::remove_dir_all(&old_workspace).ok();
        fs::remove_dir_all(dir).ok();
    }
}
