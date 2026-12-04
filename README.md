# TMS

Tomcat 应用启动编排器。管理项目、JDK 与 Tomcat，一键启动一个或多个 Web 应用。

## 核心特性

- **资源可管理**：项目 / JDK / Tomcat 以名称注册，独立增删改查
- **单实例多上下文**：一个项目只启动一个 Tomcat，多个 war 或目录按 `context-path` 部署
- **热部署**：目录形式的部署源自动开启 `reloadable`
- **前后台运行**：默认前台阻塞，支持 `-b` 后台脱离
- **可观测**：`status` / `logs` / `doctor` 覆盖运行状态与诊断

## 快速上手

```shell
# 初始化配置目录
tms init

# 注册并设为默认
tms jdk add temurin-17 /path/to/jdk
tms jdk default temurin-17
tms tomcat add tomcat-9 /path/to/tomcat
tms tomcat default tomcat-9

# 创建项目并添加部署单元
tms project add demo
tms project item add demo web --doc-base ./target/app.war --context-path /web
tms project item add demo dev --doc-base ./target/webapp --context-path /dev

# 查看计划并启动
tms run demo --dry-run
tms run demo -a
```

## 运行

```shell
tms run <project> [选项]
```

| 选项 | 说明 |
|------|------|
| `-a, --all` | 部署全部子项 |
| `-i, --item <name>` | 部署指定子项，可重复 |
| `-d, --debug` | 启用 JPDA 调试 |
| `-b, --background` | 后台运行（默认前台阻塞） |
| `--http-port <p>` | 覆盖 HTTP 端口 |
| `--server-port <p>` | 覆盖 Server 端口 |
| `--jpda-port <p>` | 覆盖 JPDA 端口 |
| `--dry-run` | 只打印计划，不落盘不启动 |

## 命令总览

| 命令 | 说明 |
|------|------|
| `tms init` | 引导式初始化配置目录 |
| `tms config show\|path\|validate\|sample` | 查看、校验与生成配置 |
| `tms project list\|add\|remove\|show\|edit\|enable\|disable` | 项目管理 |
| `tms project item list\|add\|remove <project>` | 子项管理 |
| `tms jdk list\|add\|remove\|default\|info\|detect\|bind` | JDK 管理 |
| `tms tomcat list\|add\|remove\|default\|info\|detect\|ports\|bind` | Tomcat 管理 |
| `tms run <project>` | 启动项目 |
| `tms stop [project]` | 停止运行实例 |
| `tms status` | 查看运行实例状态 |
| `tms logs [project] [-f]` | 查看日志（`-f` 跟随） |
| `tms clean <project>\|-a` | 清理缓存目录 |
| `tms doctor` | 环境诊断 |
| `tms completion <shell>` | 生成 shell 补全脚本 |

## 全局选项

| 选项 | 说明 |
|------|------|
| `-c, --config <path>` | 指定配置文件路径 |
| `--json` | 以 JSON 输出（适合脚本） |
| `--plain` | 纯文本输出（无颜色） |
| `--no-color` | 禁用颜色 |
| `-y, --yes` | 跳过确认提示 |
| `-v, --verbose` | 详细日志 |
| `-q, --quiet` | 静默模式 |

## 配置

配置目录默认随构建模式变化：

| 构建模式 | 配置目录 | 缓存目录 |
|----------|----------|----------|
| 开发（debug） | `.dev/config` | `.dev/cache` |
| 发布（release） | 系统配置目录下 `tms`（Linux 默认 `$HOME/.config/tms`） | 系统缓存目录下 `tms`（默认 `$HOME/.cache/tms`） |

配置分为三个文件：

- `config.toml`：全局默认值与运行行为
- `registry.toml`：JDK / Tomcat 注册表
- `projects.toml`：项目与子项定义；项目较多时可在 `projects.d/` 中按项目拆分

执行 `tms config sample` 可输出带默认值的示例配置。

## 部署源

子项的 `doc_base` 可以是：

- **war 文件**：`reloadable` 默认关闭
- **已编译目录**：`reloadable` 默认开启，修改 `WEB-INF/classes` 后 Tomcat 自动重载

部署源不会被复制进 Tomcat，`server.xml` 的 `Context docBase` 直接指向原路径。

## 退出码

| 码 | 含义 |
|----|------|
| 0 | 成功 |
| 1 | 一般错误 |
| 2 | 用法错误 |
| 3 | 配置错误 |
| 4 | 资源不存在 |

## 构建与测试

```shell
cargo build --release
cargo test
cargo clippy --all-targets
```
