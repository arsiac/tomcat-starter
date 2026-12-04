//! 子进程启动与端口预检。

use std::io;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, ExitStatus};

use crate::domain::{RunPlan, PortSet};

use super::{platform, tomcat};

/// 启动 catalina 子进程。
pub fn spawn(plan: &RunPlan, workspace: &Path) -> io::Result<Child> {
    let script = platform::catalina_script(&plan.runtime.tomcat_home);
    let env = tomcat::build_env(plan, workspace);
    Command::new(script)
        .current_dir(workspace)
        .envs(env)
        .arg("run")
        .spawn()
}

/// 等待子进程退出。
pub fn wait(child: &mut Child) -> io::Result<ExitStatus> {
    child.wait()
}

/// 检查端口集合是否全部可用。
pub fn ports_available(ports: &PortSet) -> io::Result<()> {
    for port in [ports.http, ports.server, ports.jpda] {
        if TcpListener::bind(("127.0.0.1", port)).is_err() {
            return Err(io::Error::other(format!("端口 {port} 已被占用")));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 验证端口预检对明显非法端口失败。
    #[test]
    fn invalid_port_fails() {
        let ports = PortSet {
            http: 80,
            server: 8005,
            jpda: 8000,
        };
        assert!(ports_available(&ports).is_err());
    }
}
