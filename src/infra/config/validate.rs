//! 配置校验。

use std::collections::HashSet;
use std::env;
use std::path::PathBuf;

use super::loader::ConfigRepo;

/// 配置问题。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ConfigIssue {
    /// 问题所在文件。
    pub file: String,
    /// 问题描述。
    pub message: String,
}

impl std::fmt::Display for ConfigIssue {
    /// 输出人类可读的问题描述。
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.file, self.message)
    }
}

/// 校验全部配置，返回问题列表。
///
/// 列表为空表示配置有效。
pub fn validate(repo: &ConfigRepo) -> Vec<ConfigIssue> {
    let mut issues = Vec::new();

    let global_ports = repo.global.default.ports.to_override();
    check_ports(&global_ports, "config.toml", &mut issues);

    let mut jdk_names = HashSet::new();
    for entry in &repo.registry.jdk {
        if !jdk_names.insert(entry.name.as_str()) {
            issues.push(issue("registry.toml", format!("JDK 名称重复: {}", entry.name)));
        }
        check_path(&entry.path, "registry.toml", "JDK 路径", &mut issues);
    }

    let mut tomcat_names = HashSet::new();
    for entry in &repo.registry.tomcat {
        if !tomcat_names.insert(entry.name.as_str()) {
            issues.push(issue(
                "registry.toml",
                format!("Tomcat 名称重复: {}", entry.name),
            ));
        }
        check_path(&entry.path, "registry.toml", "Tomcat 路径", &mut issues);
    }

    let mut project_names = HashSet::new();
    for project in &repo.projects {
        if !project_names.insert(project.name.as_str()) {
            issues.push(issue(
                "projects.toml",
                format!("项目名称重复: {}", project.name),
            ));
        }
        if let Some(ref ports) = project.ports {
            check_ports(&ports.to_override(), "projects.toml", &mut issues);
        }

        check_reference(project.jdk.as_deref(), &jdk_names, "JAVA_HOME", &mut issues);
        check_reference(
            project.tomcat.as_deref(),
            &tomcat_names,
            "CATALINA_HOME",
            &mut issues,
        );

        let mut item_names = HashSet::new();
        let mut context_paths = HashSet::new();
        for item in &project.items {
            if !item_names.insert(item.name.as_str()) {
                issues.push(issue(
                    "projects.toml",
                    format!("项目 {} 子项名称重复: {}", project.name, item.name),
                ));
            }
            if !context_paths.insert(item.context_path.as_deref().unwrap_or("")) {
                issues.push(issue(
                    "projects.toml",
                    format!("项目 {} context-path 重复", project.name),
                ));
            }
            check_path(
                &item.doc_base,
                "projects.toml",
                "doc_base",
                &mut issues,
            );
        }
    }

    issues
}

/// 构造配置问题。
fn issue(file: &str, message: String) -> ConfigIssue {
    ConfigIssue {
        file: file.into(),
        message,
    }
}

/// 检查端口是否都在有效范围内。
fn check_ports(ports: &crate::domain::PortSet, file: &str, issues: &mut Vec<ConfigIssue>) {
    let values = [
        ("http", ports.http),
        ("server", ports.server),
        ("jpda", ports.jpda),
    ];
    for (name, port) in values {
        if port != 0 && !(1024..=65535).contains(&port) {
            issues.push(issue(
                file,
                format!("端口 {name} 超出范围: {port}（应为 1024-65535）"),
            ));
        }
    }
}

/// 检查路径是否存在。
fn check_path(path: &std::path::Path, file: &str, label: &str, issues: &mut Vec<ConfigIssue>) {
    if !path.exists() {
        issues.push(issue(
            file,
            format!("{label} 路径不存在: {}", path.display()),
        ));
    }
}

/// 检查 JDK/Tomcat 引用是否可解析。
fn check_reference(
    reference: Option<&str>,
    names: &HashSet<&str>,
    env_var: &str,
    issues: &mut Vec<ConfigIssue>,
) {
    let Some(name) = reference else {
        return;
    };
    if names.contains(name) {
        return;
    }
    if PathBuf::from(name).exists() {
        return;
    }
    if env::var_os(env_var).is_some() {
        return;
    }
    issues.push(issue(
        "projects.toml",
        format!("运行时引用无法解析: {name}（未注册且环境变量 {env_var} 未设置）"),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::config::{load, ConfigSource};
    use std::fs;

    /// 验证校验能汇总端口越界与 context-path 重复问题。
    #[test]
    fn validate_reports_multiple_issues() {
        let dir = env::temp_dir().join(format!("tms-validate-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("目录应可创建");
        fs::write(
            dir.join("config.toml"),
            "[default.ports]\nhttp = 80\nserver = 8005\njpda = 8000\n",
        )
        .expect("配置应可写入");
        let war = dir.join("app.war");
        fs::write(&war, "").expect("war 应可创建");
        fs::write(
            dir.join("projects.toml"),
            format!(
                "[[project]]\nname = \"demo\"\n\n[[project.item]]\nname = \"a\"\ndoc_base = \"{}\"\ncontext-path = \"/same\"\n\n[[project.item]]\nname = \"b\"\ndoc_base = \"{}\"\ncontext-path = \"/same\"\n",
                war.display(),
                war.display()
            ),
        )
        .expect("配置应可写入");

        let source = ConfigSource::from_dir(dir.clone());
        let repo = load(&source).expect("配置应可加载");
        let issues = validate(&repo);
        assert!(issues.iter().any(|issue| issue.message.contains("端口")));
        assert!(issues.iter().any(|issue| issue.message.contains("context-path 重复")));
        fs::remove_dir_all(dir).ok();
    }
}
