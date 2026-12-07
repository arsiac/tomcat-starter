//! 日志、清理与诊断用例。

use std::fs;
use std::io::{Read, Seek, SeekFrom};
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

/// 读取项目日志。
pub fn logs(target: &str, follow: bool) -> Result<(), UsecaseError> {
    let targets = super::instance::resolve_targets(target)?;
    let [found] = targets.as_slice() else {
        let ids = targets
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        return Err(UsecaseError::Invalid(format!(
            "{target} 有多个实例，请指定实例 ID: {ids}"
        )));
    };
    let dir = found.workspace.join("logs");
    let mut files: Vec<_> = fs::read_dir(&dir)
        .map_err(to_error)?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext == "log" || ext == "txt" || ext == "out")
        })
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(UsecaseError::NotFound(format!("{target} 没有日志")));
    }
    let mut positions = vec![0u64; files.len()];
    for (index, file) in files.iter().enumerate() {
        let content = fs::read_to_string(file).unwrap_or_default();
        print!("{content}");
        positions[index] = fs::metadata(file).map(|m| m.len()).unwrap_or(0);
    }
    if !follow {
        return Ok(());
    }
    loop {
        thread::sleep(Duration::from_millis(500));
        for (index, file) in files.iter().enumerate() {
            let Ok(mut handle) = fs::File::open(file) else {
                continue;
            };
            let Ok(len) = handle.metadata().map(|m| m.len()) else {
                continue;
            };
            if len > positions[index] {
                let _ = handle.seek(SeekFrom::Start(positions[index]));
                let mut buffer = Vec::new();
                if handle.read_to_end(&mut buffer).is_ok() {
                    print!("{}", String::from_utf8_lossy(&buffer));
                }
                positions[index] = len;
            }
        }
    }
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
