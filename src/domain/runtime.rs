//! 运行时领域模型。

use std::path::PathBuf;

/// Tomcat 实例的端口集合。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortSet {
    /// HTTP 端口，默认 8080。
    pub http: u16,
    /// Server 端口，默认 8005。
    pub server: u16,
    /// JPDA 调试端口，默认 8000。
    pub jpda: u16,
}

impl Default for PortSet {
    /// 返回默认端口 8080 / 8005 / 8000。
    fn default() -> Self {
        Self {
            http: 8080,
            server: 8005,
            jpda: 8000,
        }
    }
}

impl PortSet {
    /// 检查所有端口是否在有效范围内。
    ///
    /// 有效范围为 1024 到 65535。
    pub fn is_valid(&self) -> bool {
        [self.http, self.server, self.jpda]
            .iter()
            .all(|&port| (1024..=65535).contains(&port))
    }

    /// 用非零覆盖值合并端口，缺省保留当前值。
    pub fn merge(&self, other: &PortSet) -> Self {
        Self {
            http: if other.http != 0 { other.http } else { self.http },
            server: if other.server != 0 { other.server } else { self.server },
            jpda: if other.jpda != 0 { other.jpda } else { self.jpda },
        }
    }
}

/// 运行时：Java 与 Tomcat 的最终解析结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Runtime {
    /// JAVA_HOME 路径。
    pub java_home: PathBuf,
    /// CATALINA_HOME 路径。
    pub tomcat_home: PathBuf,
    /// 实例端口集合。
    pub ports: PortSet,
    /// 最终注入 CATALINA_OPTS 的 JVM 参数。
    pub jvm_opts: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 验证端口范围校验。
    #[test]
    fn port_range_validation() {
        assert!(PortSet::default().is_valid());
        assert!(!PortSet { http: 80, ..Default::default() }.is_valid());
        assert!(!PortSet { jpda: 1000, ..Default::default() }.is_valid());
    }

    /// 验证零值不覆盖、非零值覆盖。
    #[test]
    fn merge_keeps_zero_as_absent() {
        let base = PortSet::default();
        let override_ports = PortSet {
            http: 18080,
            server: 0,
            jpda: 0,
        };
        let merged = base.merge(&override_ports);
        assert_eq!(merged.http, 18080);
        assert_eq!(merged.server, 8005);
        assert_eq!(merged.jpda, 8000);
    }
}
