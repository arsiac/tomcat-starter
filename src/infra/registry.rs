//! 运行时资源探测。

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::config::{JdkEntry, TomcatEntry};

/// 探测本机已安装的 JDK。
///
/// 扫描环境变量与常见安装目录，按路径去重。
pub fn detect_jdks() -> Vec<JdkEntry> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    push_env(&mut candidates, "JAVA_HOME");
    push_children(&mut candidates, Path::new("/usr/lib/jvm"));
    push_children(&mut candidates, Path::new("/opt/java"));
    push_children(&mut candidates, Path::new("/Library/Java/JavaVirtualMachines"));
    push_children(&mut candidates, Path::new("C:/Program Files/Java"));
    push_children(&mut candidates, Path::new("C:/Program Files/Eclipse Adoptium"));

    let mut seen = std::collections::HashSet::new();
    let mut result = Vec::new();
    for candidate in candidates {
        let home = resolve_macos_jdk(&candidate);
        if !seen.insert(home.clone()) || !has_java(&home) {
            continue;
        }
        let version = detect_java_version(&home);
        let arch = detect_arch(&home);
        result.push(JdkEntry {
            name: suggest_name(&home, version.as_deref(), "jdk"),
            path: home,
            version,
            arch,
        });
    }
    result
}

/// 探测本机已安装的 Tomcat。
///
/// 扫描环境变量与常见安装目录，按路径去重。
pub fn detect_tomcats() -> Vec<TomcatEntry> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    push_env(&mut candidates, "CATALINA_HOME");
    push_children(&mut candidates, Path::new("/opt"));
    push_children(&mut candidates, Path::new("/usr/share"));
    push_children(&mut candidates, Path::new("/usr/local"));
    push_children(&mut candidates, Path::new("C:/"));

    let mut seen = std::collections::HashSet::new();
    let mut result = Vec::new();
    for candidate in candidates {
        if !seen.insert(candidate.clone()) || !has_catalina(&candidate) {
            continue;
        }
        let version = detect_tomcat_version(&candidate);
        result.push(TomcatEntry {
            name: suggest_name(&candidate, version.as_deref(), "tomcat"),
            path: candidate,
            version,
        });
    }
    result
}

/// 将环境变量指向的路径加入候选列表。
fn push_env(candidates: &mut Vec<PathBuf>, name: &str) {
    if let Some(value) = env::var_os(name) {
        let path = PathBuf::from(value);
        if !path.as_os_str().is_empty() {
            candidates.push(path);
        }
    }
}

/// 将目录下的直接子目录加入候选列表。
fn push_children(candidates: &mut Vec<PathBuf>, dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.path().is_dir() {
            candidates.push(entry.path());
        }
    }
}

/// 处理 macOS JDK 的 Contents/Home 结构。
fn resolve_macos_jdk(path: &Path) -> PathBuf {
    let home = path.join("Contents/Home");
    if home.join("bin/java").is_file() {
        home
    } else {
        path.to_path_buf()
    }
}

/// 判断路径是否为 JDK 安装目录。
fn has_java(home: &Path) -> bool {
    home.join("bin/java").is_file() || home.join("bin/java.exe").is_file()
}

/// 判断路径是否为 Tomcat 安装目录。
fn has_catalina(home: &Path) -> bool {
    home.join("bin/catalina.sh").is_file() || home.join("bin/catalina.bat").is_file()
}

/// 执行 java -version 提取版本号。
fn detect_java_version(home: &Path) -> Option<String> {
    let java = if cfg!(windows) { "java.exe" } else { "java" };
    let output = Command::new(home.join("bin").join(java))
        .arg("-version")
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stderr);
    text.lines()
        .find_map(|line| line.split('"').nth(1))
        .map(str::to_string)
}

/// 从释放文件识别架构。
fn detect_arch(home: &Path) -> Option<String> {
    let release = home.join("release");
    let content = fs::read_to_string(release).ok()?;
    content
        .lines()
        .find_map(|line| line.strip_prefix("OS_ARCH="))
        .map(|value| value.trim_matches('"').to_string())
}

/// 执行 version 脚本提取 Tomcat 版本。
fn detect_tomcat_version(home: &Path) -> Option<String> {
    let script = if cfg!(windows) {
        home.join("bin/version.bat")
    } else {
        home.join("bin/version.sh")
    };
    if let Ok(output) = Command::new(&script).output() {
        let text = String::from_utf8_lossy(&output.stdout);
        if let Some(version) = text
            .lines()
            .find(|line| line.contains("Version:"))
            .and_then(|line| line.split("Version:").nth(1))
        {
            return Some(version.trim().to_string());
        }
    }
    home.file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.rsplit('-').next())
        .filter(|last| last.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .map(str::to_string)
}

/// 根据目录名与版本生成注册名称。
fn suggest_name(path: &Path, version: Option<&str>, prefix: &str) -> String {
    let dir_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(prefix)
        .to_string();
    match version {
        Some(version) => {
            let major = version.split('.').next().unwrap_or(version);
            format!("{prefix}-{major}-{dir_name}")
        }
        None => format!("{prefix}-{dir_name}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 验证Mac结构解析。
    #[test]
    fn macos_home_resolution() {
        let base = env::temp_dir().join(format!("tms-macos-{}", std::process::id()));
        let home = base.join("Contents/Home/bin");
        fs::create_dir_all(&home).expect("目录应可创建");
        fs::write(home.join("java"), "").expect("java 文件应可创建");
        assert_eq!(resolve_macos_jdk(&base), base.join("Contents/Home"));
        fs::remove_dir_all(base).ok();
    }

    /// 验证探测在无匹配目录时返回空。
    #[test]
    fn detect_empty_for_plain_dir() {
        let base = env::temp_dir().join(format!("tms-empty-{}", std::process::id()));
        fs::create_dir_all(&base).expect("目录应可创建");
        assert!(!has_java(&base));
        assert!(!has_catalina(&base));
        fs::remove_dir_all(base).ok();
    }
}
