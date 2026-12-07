//! Tomcat 配置改写与环境变量构造。

use std::ffi::OsString;
use std::fs;
use std::path::Path;

use crate::domain::{Context, RunMode, RunPlan};

use super::platform;

/// 改写 server.xml：禁用自动部署、改写端口并插入全部 Context。
pub fn customize(
    workspace: &Path,
    contexts: &[Context],
    ports: &crate::domain::PortSet,
) -> std::io::Result<()> {
    let path = workspace.join("conf/server.xml");
    let content = fs::read_to_string(&path)?;
    let content = disable_auto_deploy(&content);
    let content = rewrite_ports(&content, ports);
    let content = insert_contexts(&content, contexts);
    fs::write(path, content)
}

/// 改写 Server 与 HTTP Connector 的端口。
fn rewrite_ports(xml: &str, ports: &crate::domain::PortSet) -> String {
    let result = replace_port_in_tag(xml, "<Server", ports.server);
    replace_port_in_tag(&result, "<Connector", ports.http)
}

/// 在指定标签中替换第一个 port 属性。
fn replace_port_in_tag(xml: &str, tag: &str, port: u16) -> String {
    let mut search_from = 0;
    while let Some(offset) = xml[search_from..].find(tag) {
        let start = search_from + offset;
        let Some(end_rel) = xml[start..].find('>') else {
            return xml.to_string();
        };
        let tag_content = &xml[start..start + end_rel];
        if let Some(port_offset) = tag_content.find("port=\"") {
            let value_start = start + port_offset + "port=\"".len();
            let Some(value_end_rel) = xml[value_start..].find('"') else {
                return xml.to_string();
            };
            let value_end = value_start + value_end_rel;
            let mut result = String::with_capacity(xml.len());
            result.push_str(&xml[..value_start]);
            result.push_str(&port.to_string());
            result.push_str(&xml[value_end..]);
            return result;
        }
        search_from = start + tag.len();
    }
    xml.to_string()
}

/// 在 Host 标签上关闭自动部署。
fn disable_auto_deploy(xml: &str) -> String {
    let mut result = xml.replace("autoDeploy=\"true\"", "autoDeploy=\"false\"");
    result = result.replace("deployOnStartup=\"true\"", "deployOnStartup=\"false\"");

    let Some(start) = result.find("<Host") else {
        return result;
    };
    let tag_end = result[start..].find('>').map(|offset| start + offset);
    let tag = tag_end.map(|end| &result[start..end]).unwrap_or("");
    let mut additions = String::new();
    if !tag.contains("autoDeploy=") {
        additions.push_str(" autoDeploy=\"false\"");
    }
    if !tag.contains("deployOnStartup=") {
        additions.push_str(" deployOnStartup=\"false\"");
    }
    if !additions.is_empty() {
        additions.push(' ');
        result.insert_str(start + 5, &additions);
    }
    result
}

/// 在 Host 结束标签前插入 Context 元素。
fn insert_contexts(xml: &str, contexts: &[Context]) -> String {
    let elements: String = contexts
        .iter()
        .map(|context| {
            format!(
                "    <Context path=\"{}\" docBase=\"{}\" reloadable=\"{}\" />\n",
                escape_attr(&context.path),
                escape_attr(&context.doc_base.to_string_lossy()),
                context.reloadable,
            )
        })
        .collect();
    if let Some(index) = xml.find("</Host>") {
        let mut result = String::with_capacity(xml.len() + elements.len());
        result.push_str(&xml[..index]);
        result.push_str(&elements);
        result.push_str(&xml[index..]);
        result
    } else {
        xml.to_string()
    }
}

/// 转义 XML 属性值。
fn escape_attr(value: &str) -> String {
    quick_xml::escape::escape(value).into_owned()
}

/// 构造 catalina 进程所需的环境变量。
pub fn build_env(plan: &RunPlan, workspace: &Path) -> Vec<(String, OsString)> {
    let runtime = &plan.runtime;
    let mut env = vec![
        ("JAVA_HOME".into(), runtime.java_home.as_os_str().to_os_string()),
        (
            "CATALINA_HOME".into(),
            runtime.tomcat_home.as_os_str().to_os_string(),
        ),
        ("CATALINA_BASE".into(), workspace.as_os_str().to_os_string()),
        (
            "PATH".into(),
            platform::prepend_path(&runtime.java_home),
        ),
        ("TITLE".into(), OsString::from(&plan.project.name)),
    ];
    let mut opts = runtime
        .jvm_opts
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or_default()
        .to_string();
    if plan.options.mode == RunMode::Debug {
        if !opts.is_empty() {
            opts.push(' ');
        }
        opts.push_str(&jpda_opts(runtime.ports.jpda));
    }
    if !opts.is_empty() {
        env.push(("CATALINA_OPTS".into(), OsString::from(opts)));
    }
    env
}

/// 构造 JPDA 调试参数。
pub fn jpda_opts(port: u16) -> String {
    format!(
        "-agentlib:jdwp=transport=dt_socket,server=y,suspend=n,address=*:{}",
        port
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Item, PortSet, Project, Runtime, RunOptions};
    use std::path::PathBuf;

    /// 构造测试用运行计划。
    fn plan() -> RunPlan {
        let item = Item {
            name: "web".into(),
            doc_base: PathBuf::from("/opt/wars/web.war"),
            context_path: "/web".into(),
            reloadable: None,
        };
        RunPlan {
            project: Project::new("demo".into()),
            items: vec![item.clone()],
            runtime: Runtime {
                java_home: PathBuf::from("/opt/jdk"),
                tomcat_home: PathBuf::from("/opt/tomcat"),
                ports: PortSet::default(),
                jvm_opts: None,
            },
            options: RunOptions::default(),
        }
    }

    /// 读取运行计划最终注入的 CATALINA_OPTS。
    fn catalina_opts(plan: &RunPlan) -> Option<String> {
        build_env(plan, Path::new("/tmp/base"))
            .into_iter()
            .find(|(key, _)| key == "CATALINA_OPTS")
            .map(|(_, value)| value.to_string_lossy().into_owned())
    }

    /// 验证 Context 插入与自动部署关闭。
    #[test]
    fn customize_inserts_contexts() {
        let xml = "<Server><Host name=\"localhost\"><Valve /></Host></Server>";
        let contexts = vec![Context {
            item: plan().items[0].clone(),
            path: "/web".into(),
            doc_base: PathBuf::from("/opt/wars/web.war"),
            reloadable: true,
        }];
        let result = insert_contexts(&disable_auto_deploy(xml), &contexts);
        assert!(result.contains("autoDeploy=\"false\""));
        assert!(result.contains("path=\"/web\""));
        assert!(result.contains("docBase=\"/opt/wars/web.war\""));
        assert!(result.contains("reloadable=\"true\""));
        assert!(result.contains("<Valve />"));
        assert!(result.find("Context").unwrap() < result.find("</Host>").unwrap());
    }

    /// 验证跨行 Host 上的 autoDeploy 不会因为重复属性报错。
    #[test]
    fn multiline_host_no_duplicate_autodeploy() {
        let xml = "<Server>\n  <Host name=\"localhost\" appBase=\"webapps\"\n        unpackWARs=\"true\" autoDeploy=\"true\">\n  </Host>\n</Server>";
        let result = disable_auto_deploy(xml);
        assert_eq!(result.matches("autoDeploy=").count(), 1);
        assert!(result.contains("autoDeploy=\"false\""));
        assert!(result.contains("deployOnStartup=\"false\""));
    }

    /// 验证端口改写作用于 Server 与 HTTP Connector。
    #[test]
    fn rewrite_server_and_http_ports() {
        let xml = "<Server port=\"8005\">\n<Connector port=\"8080\" protocol=\"HTTP/1.1\"/>\n<Connector port=\"8009\" protocol=\"AJP/1.3\"/>\n</Server>";
        let ports = PortSet {
            http: 18080,
            server: 18005,
            jpda: 18000,
        };
        let result = rewrite_ports(xml, &ports);
        assert!(result.contains("<Server port=\"18005\">"));
        assert!(result.contains("port=\"18080\" protocol=\"HTTP/1.1\""));
        assert!(result.contains("port=\"8009\" protocol=\"AJP/1.3\""));
    }

    /// 验证 JPDA 参数格式。
    #[test]
    fn jpda_format() {
        assert_eq!(
            jpda_opts(8000),
            "-agentlib:jdwp=transport=dt_socket,server=y,suspend=n,address=*:8000"
        );
    }

    /// 验证未配置 JVM 参数且非调试时不注入 CATALINA_OPTS。
    #[test]
    fn no_opts_no_catalina_env() {
        assert_eq!(catalina_opts(&plan()), None);
    }

    /// 验证 JVM 参数注入 CATALINA_OPTS。
    #[test]
    fn jvm_opts_env() {
        let mut plan = plan();
        plan.runtime.jvm_opts = Some("-Xmx256m".into());
        assert_eq!(catalina_opts(&plan).as_deref(), Some("-Xmx256m"));
    }

    /// 验证调试模式在 JVM 参数之后追加 JPDA 参数，不相互覆盖。
    #[test]
    fn debug_appends_jpda_to_jvm_opts() {
        let mut plan = plan();
        plan.runtime.jvm_opts = Some("-Xmx256m".into());
        plan.options.mode = RunMode::Debug;
        let opts = catalina_opts(&plan).expect("调试模式应注入 CATALINA_OPTS");
        assert!(opts.contains("-Xmx256m"));
        assert!(opts.contains("-agentlib:jdwp="));
        assert!(opts.find("-Xmx256m").unwrap() < opts.find("-agentlib:jdwp=").unwrap());
    }

    /// 验证未配置 JVM 参数时调试模式仍注入 JPDA 参数。
    #[test]
    fn debug_mode_env() {
        let mut plan = plan();
        plan.options.mode = RunMode::Debug;
        assert_eq!(
            catalina_opts(&plan).as_deref(),
            Some(jpda_opts(PortSet::default().jpda).as_str())
        );
    }
}
