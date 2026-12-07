//! 配置文件加载与领域对象合并。

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

use crate::domain::{Item, PortSet, Project, Runtime, RuntimeOverride};

use super::error::ConfigError;
use super::model::{GlobalConfig, ProjectsConfig, RegistryConfig};

/// 配置来源的路径集合。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigSource {
    /// 配置文件根目录。
    pub dir: PathBuf,
    /// 全局配置文件路径。
    pub global: PathBuf,
    /// 注册表文件路径。
    pub registry: PathBuf,
    /// 项目配置文件路径。
    pub projects: PathBuf,
    /// 项目拆分目录路径。
    pub projects_d: PathBuf,
}

impl ConfigSource {
    /// 按构建模式发现默认配置路径。
    ///
    /// release 使用 XDG 配置目录，debug 使用项目内 .dev/config。
    pub fn discover() -> Result<Self, ConfigError> {
        Ok(Self::from_dir(crate::infra::paths::config_dir()?))
    }

    /// 从自定义配置文件路径构造来源。
    ///
    /// 其余文件仍从同目录读取。
    pub fn from_file(path: PathBuf) -> Self {
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        Self {
            global: path,
            registry: dir.join("registry.toml"),
            projects: dir.join("projects.toml"),
            projects_d: dir.join("projects.d"),
            dir,
        }
    }

    /// 从配置目录构造来源。
    pub fn from_dir(dir: PathBuf) -> Self {
        Self {
            global: dir.join("config.toml"),
            registry: dir.join("registry.toml"),
            projects: dir.join("projects.toml"),
            projects_d: dir.join("projects.d"),
            dir,
        }
    }
}

/// 已加载的全部配置。
#[derive(Debug, Clone)]
pub struct ConfigRepo {
    /// 全局配置。
    pub global: GlobalConfig,
    /// 运行时注册表。
    pub registry: RegistryConfig,
    /// 项目条目，已合并 projects.d/。
    pub projects: Vec<crate::infra::config::ProjectEntry>,
    /// 配置来源路径。
    pub source: ConfigSource,
    /// 各项目文件及其原始条目，用于写回定位。
    pub project_files: Vec<(PathBuf, Vec<crate::infra::config::ProjectEntry>)>,
}

/// 加载全部配置文件。
///
/// 文件缺失时返回对应类型的默认值。
pub fn load(source: &ConfigSource) -> Result<ConfigRepo, ConfigError> {
    let global: GlobalConfig = read_toml_or_default(&source.global)?;
    let registry: RegistryConfig = read_toml_or_default(&source.registry)?;
    let mut projects: ProjectsConfig = read_toml_or_default(&source.projects)?;
    let mut project_files = vec![(source.projects.clone(), projects.projects.clone())];

    if source.projects_d.is_dir() {
        let entries = fs::read_dir(&source.projects_d).map_err(|e| ConfigError::Read {
            path: source.projects_d.clone(),
            message: e.to_string(),
        })?;
        let mut files: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
            .collect();
        files.sort();
        for file in files {
            let extra: ProjectsConfig = read_toml(&file)?;
            project_files.push((file.clone(), extra.projects.clone()));
            for project in extra.projects {
                if let Some(existing) = projects.projects.iter_mut().find(|p| p.name == project.name) {
                    *existing = project;
                } else {
                    projects.projects.push(project);
                }
            }
        }
    }

    Ok(ConfigRepo {
        global,
        registry,
        projects: projects.projects,
        source: source.clone(),
        project_files,
    })
}

/// 读取 TOML 文件，缺失时返回默认值。
fn read_toml_or_default<T>(path: &Path) -> Result<T, ConfigError>
where
    T: DeserializeOwned + Default,
{
    if !path.exists() {
        return Ok(T::default());
    }
    read_toml(path)
}

/// 读取并解析 TOML 文件。
fn read_toml<T>(path: &Path) -> Result<T, ConfigError>
where
    T: DeserializeOwned,
{
    let content = fs::read_to_string(path).map_err(|e| ConfigError::Read {
        path: path.to_path_buf(),
        message: e.to_string(),
    })?;
    toml::from_str(&content).map_err(|e| ConfigError::Parse {
        path: path.to_path_buf(),
        message: e.to_string(),
    })
}

impl ConfigRepo {
    /// 将所有项目条目转换为领域对象。
    ///
    /// 端口与 JDK/Tomcat 引用在调用时解析。
    pub fn build_projects(&self) -> Vec<Project> {
        self.projects
            .iter()
            .filter(|entry| entry.enabled)
            .map(|entry| {
                let items: Vec<Item> = entry
                    .items
                    .iter()
                    .map(|item| Item {
                        name: item.name.clone(),
                        doc_base: expand_path(&item.doc_base),
                        context_path: item
                            .context_path
                            .clone()
                            .unwrap_or_else(|| format!("/{}", item.name)),
                        reloadable: item.reloadable,
                    })
                    .collect();
                Project {
                    name: entry.name.clone(),
                    enabled: entry.enabled,
                    items,
                    runtime_override: RuntimeOverride {
                        jdk: entry.jdk.clone(),
                        tomcat: entry.tomcat.clone(),
                        ports: entry.ports.map(|ports| ports.to_override()),
                        jvm_opts: entry.jvm_opts.clone(),
                    },
                }
            })
            .collect()
    }

    /// 解析运行时：合并全局、项目和命令行三级配置。
    pub fn resolve_runtime(
        &self,
        project_override: &RuntimeOverride,
        cli_ports: Option<crate::infra::config::PortConfig>,
    ) -> Result<Runtime, ConfigError> {
        let mut ports = PortSet::default().merge(&self.global.default.ports.to_override());
        if let Some(project) = &project_override.ports {
            ports = ports.merge(project);
        }
        if let Some(cli) = &cli_ports {
            ports = ports.merge(&cli.to_override());
        }

        let jdk_ref = project_override
            .jdk
            .as_deref()
            .or(self.global.default.jdk.as_deref());
        let tomcat_ref = project_override
            .tomcat
            .as_deref()
            .or(self.global.default.tomcat.as_deref());

        Ok(Runtime {
            java_home: self.resolve_jdk(jdk_ref)?,
            tomcat_home: self.resolve_tomcat(tomcat_ref)?,
            ports,
            jvm_opts: project_override.jvm_opts.clone(),
        })
    }

    /// 解析 JDK 引用：注册表名称、路径、环境变量。
    fn resolve_jdk(&self, reference: Option<&str>) -> Result<PathBuf, ConfigError> {
        if let Some(name) = reference {
            if let Some(entry) = self.registry.jdk.iter().find(|e| e.name == name) {
                return Ok(expand_path(&entry.path));
            }
            let path = expand_path(&PathBuf::from(name));
            if path.exists() {
                return Ok(path);
            }
        }
        env::var_os("JAVA_HOME")
            .map(PathBuf::from)
            .ok_or_else(|| ConfigError::UnresolvedResource(reference.unwrap_or("JAVA_HOME").into()))
    }

    /// 解析 Tomcat 引用：注册表名称、路径、环境变量。
    fn resolve_tomcat(&self, reference: Option<&str>) -> Result<PathBuf, ConfigError> {
        if let Some(name) = reference {
            if let Some(entry) = self.registry.tomcat.iter().find(|e| e.name == name) {
                return Ok(expand_path(&entry.path));
            }
            let path = expand_path(&PathBuf::from(name));
            if path.exists() {
                return Ok(path);
            }
        }
        env::var_os("CATALINA_HOME")
            .map(PathBuf::from)
            .ok_or_else(|| {
                ConfigError::UnresolvedResource(reference.unwrap_or("CATALINA_HOME").into())
            })
    }
}

/// 展开路径中的 ~ 与环境变量。
fn expand_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    let expanded = if let Some(rest) = text.strip_prefix("~/") {
        match dirs::home_dir() {
            Some(home) => home.join(rest).to_string_lossy().into_owned(),
            None => text.into_owned(),
        }
    } else {
        text.into_owned()
    };
    PathBuf::from(expand_env_vars(&expanded))
}

/// 展开 $VAR 与 ${VAR} 形式的环境变量。
fn expand_env_vars(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '$' && index + 1 < chars.len() {
            if chars[index + 1] == '{' {
                if let Some(end) = chars[index + 2..].iter().position(|&c| c == '}') {
                    let name: String = chars[index + 2..index + 2 + end].iter().collect();
                    if let Ok(value) = env::var(&name) {
                        output.push_str(&value);
                        index += 3 + end;
                        continue;
                    }
                }
            } else {
                let mut end = index + 1;
                while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '_') {
                    end += 1;
                }
                if end > index + 1 {
                    let name: String = chars[index + 1..end].iter().collect();
                    if let Ok(value) = env::var(&name) {
                        output.push_str(&value);
                        index = end;
                        continue;
                    }
                }
            }
        }
        output.push(chars[index]);
        index += 1;
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{DeployableKind, PortSet};
    use crate::infra::config::PortConfig;

    /// 创建隔离的临时配置目录。
    fn temp_dir(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("tms-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("临时目录应可创建");
        dir
    }

    /// 验证端口按全局、项目、命令行顺序覆盖。
    #[test]
    fn port_merge_respects_priority() {
        let global = PortConfig {
            http: Some(8081),
            ..Default::default()
        };
        let project = PortConfig {
            server: Some(8006),
            ..Default::default()
        };
        let cli = PortConfig {
            jpda: Some(9000),
            ..Default::default()
        };
        let ports = PortSet::default()
            .merge(&global.to_override())
            .merge(&project.to_override())
            .merge(&cli.to_override());
        assert_eq!(
            ports,
            PortSet {
                http: 8081,
                server: 8006,
                jpda: 9000
            }
        );
    }

    /// 验证项目构建：context-path 默认值、类型推断与热部署开关。
    #[test]
    fn build_projects_infers_item_properties() {
        let dir = temp_dir("build");
        let war = dir.join("app.war");
        fs::write(&war, "").expect("war 文件应可创建");
        let webapp = dir.join("webapp");
        fs::create_dir_all(&webapp).expect("目录应可创建");

        let content = format!(
            "[[project]]\nname = \"demo\"\n\n[[project.item]]\nname = \"one\"\ndoc_base = \"{}\"\n\n[[project.item]]\nname = \"two\"\ndoc_base = \"{}\"\n",
            war.display(),
            webapp.display()
        );
        fs::write(dir.join("projects.toml"), content).expect("配置应可写入");

        let source = ConfigSource::from_dir(dir);
        let repo = load(&source).expect("配置应可加载");
        let projects = repo.build_projects();

        assert_eq!(projects.len(), 1);
        let items = &projects[0].items;
        assert_eq!(items[0].context_path, "/one");
        assert_eq!(items[0].kind(), DeployableKind::War);
        assert!(!items[0].is_reloadable());
        assert_eq!(items[1].context_path, "/two");
        assert_eq!(items[1].kind(), DeployableKind::Directory);
        assert!(items[1].is_reloadable());
    }

    /// 验证 jvm_opts 从项目配置传递到最终运行时。
    #[test]
    fn jvm_opts_flows_into_runtime() {
        let dir = temp_dir("jvm-opts");
        let jdk = dir.join("jdk");
        let tomcat = dir.join("tomcat");
        fs::create_dir_all(&jdk).expect("JDK 目录应可创建");
        fs::create_dir_all(&tomcat).expect("Tomcat 目录应可创建");
        fs::write(
            dir.join("config.toml"),
            "[default]\njdk = \"jdk\"\ntomcat = \"tomcat\"\n",
        )
        .expect("配置应可写入");
        fs::write(
            dir.join("registry.toml"),
            format!(
                "[[jdk]]\nname = \"jdk\"\npath = \"{}\"\n\n[[tomcat]]\nname = \"tomcat\"\npath = \"{}\"\n",
                jdk.display(),
                tomcat.display()
            ),
        )
        .expect("注册表应可写入");
        fs::write(
            dir.join("projects.toml"),
            "[[project]]\nname = \"demo\"\njvm_opts = \"-Xmx256m\"\n",
        )
        .expect("项目配置应可写入");

        let source = ConfigSource::from_dir(dir.clone());
        let repo = load(&source).expect("配置应可加载");
        let projects = repo.build_projects();
        assert_eq!(
            projects[0].runtime_override.jvm_opts.as_deref(),
            Some("-Xmx256m")
        );
        let runtime = repo
            .resolve_runtime(&projects[0].runtime_override, None)
            .expect("运行时应可解析");
        assert_eq!(runtime.jvm_opts.as_deref(), Some("-Xmx256m"));
        fs::remove_dir_all(dir).ok();
    }

    /// 验证项目未配置端口时继承全局端口，部分配置时逐字段覆盖。
    #[test]
    fn resolve_runtime_merges_ports_without_default_override() {
        let dir = temp_dir("port-merge");
        let jdk = dir.join("jdk");
        let tomcat = dir.join("tomcat");
        fs::create_dir_all(&jdk).expect("JDK 目录应可创建");
        fs::create_dir_all(&tomcat).expect("Tomcat 目录应可创建");
        fs::write(
            dir.join("config.toml"),
            "[default]\njdk = \"jdk\"\ntomcat = \"tomcat\"\n[default.ports]\nhttp = 18080\nserver = 18005\njpda = 18000\n",
        )
        .expect("配置应可写入");
        fs::write(
            dir.join("registry.toml"),
            format!(
                "[[jdk]]\nname = \"jdk\"\npath = \"{}\"\n\n[[tomcat]]\nname = \"tomcat\"\npath = \"{}\"\n",
                jdk.display(),
                tomcat.display()
            ),
        )
        .expect("注册表应可写入");
        fs::write(
            dir.join("projects.toml"),
            "[[project]]\nname = \"inherit\"\n\n[[project]]\nname = \"partial\"\n[project.ports]\nhttp = 19080\n",
        )
        .expect("项目配置应可写入");

        let source = ConfigSource::from_dir(dir.clone());
        let repo = load(&source).expect("配置应可加载");
        let projects = repo.build_projects();
        let inherit = projects
            .iter()
            .find(|project| project.name == "inherit")
            .expect("项目应存在");
        let partial = projects
            .iter()
            .find(|project| project.name == "partial")
            .expect("项目应存在");

        let runtime = repo
            .resolve_runtime(&inherit.runtime_override, None)
            .expect("运行时应可解析");
        assert_eq!(runtime.ports.http, 18080);
        assert_eq!(runtime.ports.server, 18005);
        assert_eq!(runtime.ports.jpda, 18000);

        let runtime = repo
            .resolve_runtime(&partial.runtime_override, None)
            .expect("运行时应可解析");
        assert_eq!(runtime.ports.http, 19080);
        assert_eq!(runtime.ports.server, 18005);
        assert_eq!(runtime.ports.jpda, 18000);

        let cli = PortConfig {
            http: Some(20080),
            ..Default::default()
        };
        let runtime = repo
            .resolve_runtime(&partial.runtime_override, Some(cli))
            .expect("运行时应可解析");
        assert_eq!(runtime.ports.http, 20080);
        assert_eq!(runtime.ports.server, 18005);
        assert_eq!(runtime.ports.jpda, 18000);
        fs::remove_dir_all(dir).ok();
    }

    /// 验证 projects.d 中同名项目整体覆盖 projects.toml。
    #[test]
    fn projects_d_overrides_duplicate_name() {
        let dir = temp_dir("override");
        fs::create_dir_all(dir.join("projects.d")).expect("目录应可创建");
        fs::write(
            dir.join("projects.toml"),
            "[[project]]\nname = \"demo\"\n\n[[project.item]]\nname = \"old\"\ndoc_base = \"/tmp/old.war\"\n",
        )
        .expect("配置应可写入");
        fs::write(
            dir.join("projects.d/demo.toml"),
            "[[project]]\nname = \"demo\"\n\n[[project.item]]\nname = \"new\"\ndoc_base = \"/tmp/new.war\"\n",
        )
        .expect("配置应可写入");

        let source = ConfigSource::from_dir(dir);
        let repo = load(&source).expect("配置应可加载");
        assert_eq!(repo.projects.len(), 1);
        assert_eq!(repo.projects[0].items[0].name, "new");
    }
}
