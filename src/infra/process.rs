//! 子进程启动与端口预检。

use std::fs::{self, OpenOptions};
use std::io;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};

use crate::domain::{RunPlan, PortSet};

use super::{platform, tomcat};

/// 启动 catalina 子进程。
///
/// 子进程输出始终写入工作区日志 catalina.out；detached 为 true 时另创建新进程组。
pub fn spawn(plan: &RunPlan, workspace: &Path, detached: bool) -> io::Result<Child> {
    let script = platform::catalina_script(&plan.runtime.tomcat_home);
    let env = tomcat::build_env(plan, workspace);
    let mut command = Command::new(script);
    command.current_dir(workspace).envs(env).arg("run");
    redirect_output(&mut command, workspace)?;
    if detached {
        detach(&mut command);
    }
    command.spawn()
}

/// 将子进程的输入输出接到工作区日志 catalina.out。
fn redirect_output(command: &mut Command, workspace: &Path) -> io::Result<()> {
    fs::create_dir_all(workspace.join("logs"))?;
    let log = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(workspace.join("logs/catalina.out"))?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log));
    Ok(())
}

/// 配置命令脱离当前进程组。
#[cfg(unix)]
fn detach(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

/// 配置命令脱离当前进程组。
#[cfg(windows)]
fn detach(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x00000008;
    command.creation_flags(DETACHED_PROCESS);
}

/// 等待子进程退出。
pub fn wait(child: &mut Child) -> io::Result<ExitStatus> {
    child.wait()
}

/// 终止指定 pid 的进程。
#[cfg(unix)]
pub fn terminate(pid: u32) -> io::Result<()> {
    let status = Command::new("kill").arg(pid.to_string()).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("终止进程 {pid} 失败")))
    }
}

/// 终止指定 pid 的进程。
#[cfg(windows)]
pub fn terminate(pid: u32) -> io::Result<()> {
    let status = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("终止进程 {pid} 失败")))
    }
}

/// 检查进程是否存活。
#[cfg(unix)]
pub fn alive(pid: u32) -> bool {
    std::path::Path::new(&format!("/proc/{pid}")).exists()
}

/// 检查进程是否存活。
#[cfg(windows)]
pub fn alive(pid: u32) -> bool {
    Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}")])
        .output()
        .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains(&pid.to_string()))
}

/// 检查端口集合是否全部可用，返回所有被占用的端口。
///
/// 绑定 0.0.0.0 检测，覆盖 Tomcat 监听所有网卡的场景。
pub fn check_ports(ports: &PortSet) -> Vec<u16> {
    [("HTTP", ports.http), ("Server", ports.server), ("JPDA", ports.jpda)]
        .into_iter()
        .filter(|(_, port)| *port != 0 && TcpListener::bind(("0.0.0.0", *port)).is_err())
        .map(|(_, port)| port)
        .collect()
}

/// 检查端口集合是否全部可用。
pub fn ports_available(ports: &PortSet) -> io::Result<()> {
    let occupied = check_ports(ports);
    if occupied.is_empty() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "端口已被占用: {}",
            occupied
                .iter()
                .map(u16::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        )))
    }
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

    /// 验证占用端口可被检测，且报告端口号。
    #[test]
    fn occupied_port_detected() {
        let listener = TcpListener::bind(("0.0.0.0", 0)).expect("端口应可绑定");
        let port = listener.local_addr().expect("地址应可获取").port();
        let ports = PortSet {
            http: port,
            server: 0,
            jpda: 0,
        };
        let occupied = check_ports(&ports);
        assert_eq!(occupied, vec![port]);
    }

    /// 验证零端口被跳过。
    #[test]
    fn zero_ports_skipped() {
        let ports = PortSet {
            http: 0,
            server: 0,
            jpda: 0,
        };
        assert!(check_ports(&ports).is_empty());
    }

    /// 验证子进程输出被重定向到工作区日志。
    #[cfg(unix)]
    #[test]
    fn output_goes_to_log_file() {
        let workspace = std::env::temp_dir().join(format!("tms-redirect-{}", std::process::id()));
        let _ = fs::remove_dir_all(&workspace);
        let mut command = Command::new("sh");
        command.args(["-c", "printf out; printf err >&2"]);
        redirect_output(&mut command, &workspace).expect("重定向应成功");
        assert!(command.status().expect("子进程应可运行").success());
        let content = fs::read_to_string(workspace.join("logs/catalina.out"))
            .expect("日志文件应可读取");
        assert_eq!(content, "outerr");
        fs::remove_dir_all(workspace).ok();
    }

    /// 验证每次启动截断已有 catalina.out。
    #[cfg(unix)]
    #[test]
    fn output_truncates_previous_log() {
        let workspace = std::env::temp_dir().join(format!("tms-truncate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&workspace);
        fs::create_dir_all(workspace.join("logs")).expect("日志目录应可创建");
        fs::write(workspace.join("logs/catalina.out"), "old").expect("旧日志应可写入");
        let mut command = Command::new("sh");
        command.args(["-c", "printf new"]);
        redirect_output(&mut command, &workspace).expect("重定向应成功");
        assert!(command.status().expect("子进程应可运行").success());
        let content = fs::read_to_string(workspace.join("logs/catalina.out"))
            .expect("日志文件应可读取");
        assert_eq!(content, "new");
        fs::remove_dir_all(workspace).ok();
    }
}
