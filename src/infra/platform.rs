//! 平台适配：可执行文件名与路径分隔符。

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// 返回 catalina 启动脚本路径。
pub fn catalina_script(tomcat_home: &Path) -> PathBuf {
    let name = if cfg!(windows) {
        "bin/catalina.bat"
    } else {
        "bin/catalina.sh"
    };
    tomcat_home.join(name)
}

/// 返回 java 可执行文件路径。
pub fn java_executable(java_home: &Path) -> PathBuf {
    let name = if cfg!(windows) { "java.exe" } else { "java" };
    java_home.join("bin").join(name)
}

/// 返回 PATH 环境变量的分隔符。
pub fn path_separator() -> char {
    if cfg!(windows) { ';' } else { ':' }
}

/// 将目录前置到 PATH 环境变量。
pub fn prepend_path(dir: &Path) -> OsString {
    let current = std::env::var_os("PATH").unwrap_or_default();
    let mut result = dir.as_os_str().to_os_string();
    result.push(path_separator().to_string());
    result.push(current);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 验证 catalina 脚本路径按平台拼接。
    #[test]
    fn catalina_path() {
        let home = Path::new("/opt/tomcat");
        let script = catalina_script(home);
        assert!(script.to_string_lossy().contains("catalina"));
        assert!(script.starts_with(home));
    }

    /// 验证 java 可执行文件路径按平台拼接。
    #[test]
    fn java_path() {
        let home = Path::new("/opt/jdk");
        let java = java_executable(home);
        assert!(java.to_string_lossy().contains("java"));
        assert!(java.starts_with(home.join("bin")));
    }
}
