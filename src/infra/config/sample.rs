//! 示例配置生成。

use super::model::{
    DefaultSection, GlobalConfig, ItemEntry, JdkEntry, PortConfig, ProjectEntry, ProjectsConfig,
    RegistryConfig, TomcatEntry,
};

/// 生成三个配置文件的示例文本。
///
/// 示例由带默认值的配置结构序列化产生，与解析结果同源。
pub fn sample() -> String {
    let global = GlobalConfig {
        default: DefaultSection {
            jdk: Some("temurin-17".into()),
            tomcat: Some("tomcat-9".into()),
            ports: PortConfig::sample(),
        },
        ..Default::default()
    };

    let registry = RegistryConfig {
        jdk: vec![JdkEntry {
            name: "temurin-17".into(),
            path: "/usr/lib/jvm/temurin-17".into(),
            version: Some("17.0.9".into()),
            arch: Some("x86_64".into()),
        }],
        tomcat: vec![TomcatEntry {
            name: "tomcat-9".into(),
            path: "/opt/tomcat9".into(),
            version: Some("9.0.85".into()),
        }],
    };

    let projects = ProjectsConfig {
        projects: vec![ProjectEntry {
            name: "demo".into(),
            enabled: true,
            jdk: None,
            tomcat: None,
            ports: None,
            jvm_opts: Some("-Xms256m -Xmx512m".into()),
            items: vec![ItemEntry {
                name: "web".into(),
                doc_base: "/opt/wars/demo.war".into(),
                context_path: Some("/web".into()),
                reloadable: None,
            }],
        }],
    };

    format!(
        "# config.toml\n{}\n# registry.toml\n{}\n# projects.toml\n{}",
        to_string(&global),
        to_string(&registry),
        to_string(&projects),
    )
}

/// 将配置结构序列化为 TOML 文本。
fn to_string<T: serde::Serialize>(value: &T) -> String {
    toml::to_string_pretty(value).expect("示例配置结构必须可序列化")
}
