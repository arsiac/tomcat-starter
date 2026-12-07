//! 日志、清理与诊断用例。

use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use serde::Serialize;

use crate::infra::config::ConfigRepo;
use crate::infra::{paths, process, workspace};

use super::error::UsecaseError;

/// 诊断结果项。
#[derive(Debug, Clone, Serialize)]
pub struct CheckResult {
    /// 检查项名称。
    pub name: String,
    /// 状态：OK / WARN / FAIL。
    pub status: String,
    /// 说明。
    pub message: String,
}

/// 清理结果。
#[derive(Debug, Clone, Serialize)]
pub struct CleanResult {
    /// 被清理的路径。
    pub path: String,
    /// 是否实际清理。
    pub removed: bool,
}

/// 读取项目日志，只输出工作区的 catalina.out。
pub fn logs(target: &str, follow: bool, lines: Option<usize>) -> Result<(), UsecaseError> {
    let targets = match super::instance::resolve_targets(target) {
        Ok(targets) => Some(targets),
        Err(UsecaseError::NotFound(_)) => None,
        Err(error) => return Err(error),
    };
    let workspace = match targets {
        Some(targets) => {
            let [found] = targets.as_slice() else {
                let ids = targets
                    .iter()
                    .map(|item| item.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(UsecaseError::Invalid(format!(
                    "{target} 有多个实例，请指定实例 ID: {ids}，可用 tms status 查看"
                )));
            };
            found.workspace.clone()
        }
        None => {
            let candidate = workspace::workspace_dir(target).map_err(to_error)?;
            if !candidate.join("logs/catalina.out").is_file() {
                return Err(UsecaseError::NotFound(format!("{target} 没有实例，也没有日志")));
            }
            candidate
        }
    };
    let file = workspace.join("logs/catalina.out");
    if !file.is_file() {
        return Err(UsecaseError::NotFound(format!(
            "{target} 没有日志: {}",
            file.display()
        )));
    }
    let len = fs::metadata(&file).map_err(to_error)?.len();
    let output = match lines {
        Some(count) => read_tail_lines(&file, count).map_err(to_error)?,
        None => {
            let mut handle = fs::File::open(&file).map_err(to_error)?;
            let mut buffer = Vec::new();
            handle.read_to_end(&mut buffer).map_err(to_error)?;
            String::from_utf8_lossy(&buffer).into_owned()
        }
    };
    print_and_flush(&output);
    if !follow {
        return Ok(());
    }
    let mut position = len;
    loop {
        thread::sleep(Duration::from_millis(500));
        let Ok(mut handle) = fs::File::open(&file) else {
            continue;
        };
        let Ok(current) = handle.metadata().map(|m| m.len()) else {
            continue;
        };
        if current < position {
            position = 0;
            print_and_flush("\n--- 日志已重新生成 ---\n");
        }
        if current > position {
            let _ = handle.seek(SeekFrom::Start(position));
            let mut buffer = Vec::new();
            if handle.read_to_end(&mut buffer).is_ok() {
                print_and_flush(&String::from_utf8_lossy(&buffer));
            }
            position = current;
        }
    }
}

/// 输出文本并立即刷新，保证跟随模式下管道输出及时可见。
fn print_and_flush(text: &str) {
    print!("{text}");
    let _ = std::io::stdout().flush();
}

/// 从文件尾分块读取最后 count 行，保留原有换行。
fn read_tail_lines(path: &Path, count: usize) -> io::Result<String> {
    const CHUNK: usize = 8192;
    if count == 0 {
        return Ok(String::new());
    }
    let mut handle = fs::File::open(path)?;
    let len = handle.metadata()?.len();
    if len == 0 {
        return Ok(String::new());
    }

    let mut last = [0u8; 1];
    handle.seek(SeekFrom::Start(len - 1))?;
    handle.read_exact(&mut last)?;
    let end = if last[0] == b'\n' { len - 1 } else { len };

    let mut buffer: Vec<u8> = Vec::new();
    let mut buffer_start = end;
    let mut pos = end;
    let mut found = 0usize;
    let mut start = 0u64;
    while pos > 0 {
        let take = CHUNK.min(pos as usize);
        let begin = pos - take as u64;
        handle.seek(SeekFrom::Start(begin))?;
        let mut chunk = vec![0u8; take];
        handle.read_exact(&mut chunk)?;
        for (index, byte) in chunk.iter().enumerate().rev() {
            if *byte == b'\n' {
                found += 1;
                if found == count {
                    start = begin + index as u64 + 1;
                    break;
                }
            }
        }
        let mut combined = Vec::with_capacity(chunk.len() + buffer.len());
        combined.extend_from_slice(&chunk);
        combined.extend_from_slice(&buffer);
        buffer = combined;
        buffer_start = begin;
        if found >= count {
            break;
        }
        pos = begin;
    }
    if last[0] == b'\n' {
        buffer.push(b'\n');
    }
    let offset = (start - buffer_start) as usize;
    Ok(String::from_utf8_lossy(&buffer[offset..]).into_owned())
}

/// 清理缓存目录。
pub fn clean(target: Option<&str>, dry_run: bool) -> Result<Vec<CleanResult>, UsecaseError> {
    let base = paths::cache_dir().map_err(|error| UsecaseError::Config(error.to_string()))?;
    let targets = match target {
        Some(key) => super::instance::resolve_targets(key)?,
        None => Vec::new(),
    };
    if target.is_none() && !base.exists() {
        return Err(UsecaseError::NotFound(format!(
            "缓存目录不存在: {}",
            base.display()
        )));
    }
    let running: Vec<(String, Option<u32>)> = if target.is_some() {
        targets
            .iter()
            .map(|item| (item.id.clone(), item.state.pid))
            .collect()
    } else {
        workspace::scan_instances()
            .map_err(to_error)?
            .into_iter()
            .map(|(id, state)| (id, state.pid))
            .collect()
    };
    for (id, pid) in running {
        if pid.is_some_and(process::alive) {
            return Err(UsecaseError::Invalid(format!(
                "实例 {id} 仍在运行，请先停止"
            )));
        }
    }
    let paths: Vec<PathBuf> = match target {
        Some(_) => targets.into_iter().map(|item| item.workspace).collect(),
        None => vec![base],
    };
    if dry_run {
        return Ok(paths
            .iter()
            .map(|path| CleanResult {
                path: path.display().to_string(),
                removed: false,
            })
            .collect());
    }
    let mut results = Vec::new();
    for path in &paths {
        if path.is_dir() {
            fs::remove_dir_all(path).map_err(to_error)?;
        } else if path.exists() {
            fs::remove_file(path).map_err(to_error)?;
        }
        results.push(CleanResult {
            path: path.display().to_string(),
            removed: true,
        });
    }
    Ok(results)
}

/// 诊断环境。
pub fn doctor(repo: &ConfigRepo) -> Result<Vec<CheckResult>, UsecaseError> {
    let mut result = Vec::new();

    for jdk in &repo.registry.jdk {
        result.push(path_check(&format!("JDK {}", jdk.name), &jdk.path));
    }
    for tomcat in &repo.registry.tomcat {
        result.push(path_check(&format!("Tomcat {}", tomcat.name), &tomcat.path));
    }

    let ports = &repo.global.default.ports.to_override();
    for (name, port) in [
        ("HTTP 端口", ports.http),
        ("Server 端口", ports.server),
        ("JPDA 端口", ports.jpda),
    ] {
        if port == 0 {
            continue;
        }
        let available = process::ports_available(&crate::domain::PortSet {
            http: port,
            server: 0,
            jpda: 0,
        })
        .is_ok();
        result.push(CheckResult {
            name: name.into(),
            status: if available { "OK" } else { "FAIL" }.into(),
            message: if available {
                format!("端口 {port} 可用")
            } else {
                format!("端口 {port} 被占用")
            },
        });
    }

    match paths::cache_dir() {
        Ok(dir) => {
            let writable = fs::create_dir_all(&dir)
                .and_then(|_| fs::write(dir.join(".doctor-test"), ""))
                .is_ok();
            if writable {
                let _ = fs::remove_file(dir.join(".doctor-test"));
            }
            result.push(CheckResult {
                name: "缓存目录".into(),
                status: if writable { "OK" } else { "FAIL" }.into(),
                message: if writable {
                    format!("{} 可写", dir.display())
                } else {
                    format!("{} 不可写", dir.display())
                },
            });
        }
        Err(error) => result.push(CheckResult {
            name: "缓存目录".into(),
            status: "FAIL".into(),
            message: error.to_string(),
        }),
    }

    Ok(result)
}

/// 生成路径检查项。
fn path_check(name: &str, path: &Path) -> CheckResult {
    let exists = path.exists();
    CheckResult {
        name: name.into(),
        status: if exists { "OK" } else { "FAIL" }.into(),
        message: if exists {
            path.display().to_string()
        } else {
            format!("路径不存在: {}", path.display())
        },
    }
}

/// 将 IO 错误转为用例错误。
fn to_error(error: std::io::Error) -> UsecaseError {
    UsecaseError::Config(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 创建临时日志文件。
    fn temp_log(name: &str, content: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("tms-tail-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("临时目录应可创建");
        let path = dir.join("catalina.out");
        fs::write(&path, content).expect("日志应可写入");
        path
    }

    /// 清理临时日志文件。
    fn remove_log(path: &std::path::Path) {
        fs::remove_dir_all(path.parent().expect("应有父目录")).ok();
    }

    /// 验证末尾换行不被额外计为一行。
    #[test]
    fn tail_keeps_trailing_newline() {
        let file = temp_log("trailing", "a\nb\n");
        assert_eq!(read_tail_lines(&file, 1).expect("读取应成功"), "b\n");
        remove_log(&file);
    }

    /// 验证无末尾换行时最后一行完整输出。
    #[test]
    fn tail_without_trailing_newline() {
        let file = temp_log("no-trailing", "a\nb");
        assert_eq!(read_tail_lines(&file, 1).expect("读取应成功"), "b");
        remove_log(&file);
    }

    /// 验证行数超过总行数时返回全文。
    #[test]
    fn tail_returns_all_when_count_exceeds_lines() {
        let file = temp_log("exceeds", "a\nb\n");
        assert_eq!(read_tail_lines(&file, 5).expect("读取应成功"), "a\nb\n");
        remove_log(&file);
        let empty = temp_log("empty", "");
        assert_eq!(read_tail_lines(&empty, 1).expect("读取应成功"), "");
        remove_log(&empty);
    }

    /// 验证多行、空行与 CRLF 换行。
    #[test]
    fn tail_handles_multiple_and_crlf() {
        let file = temp_log("multiple", "a\n\nb\n");
        assert_eq!(read_tail_lines(&file, 2).expect("读取应成功"), "\nb\n");
        remove_log(&file);
        let crlf = temp_log("crlf", "a\r\nb\r\n");
        assert_eq!(read_tail_lines(&crlf, 1).expect("读取应成功"), "b\r\n");
        remove_log(&crlf);
    }

    /// 验证跨多个分块的长行也能正确取尾。
    #[test]
    fn tail_across_chunks() {
        let content = format!("{}\nlast\n", "x".repeat(20000));
        let file = temp_log("chunks", &content);
        assert_eq!(read_tail_lines(&file, 1).expect("读取应成功"), "last\n");
        remove_log(&file);
    }
}
