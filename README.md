# TMS

Tomcat 应用启动编排器。管理项目、JDK 与 Tomcat，一键启动一个或多个 Web 应用。

## 特性

- 资源可管理：项目 / JDK / Tomcat 以名称注册，独立增删改查
- 单实例多上下文：一个项目只启动一个 Tomcat，多个 war 或目录按 `context-path` 部署
- 热部署：目录形式的部署源自动开启 `reloadable`
- 前后台运行：默认前台阻塞，支持 `-b` 后台脱离

## 快速上手

```shell
tms init
tms jdk add temurin-17 /path/to/jdk && tms jdk default temurin-17
tms tomcat add tomcat-9 /path/to/tomcat && tms tomcat default tomcat-9
tms project add demo
tms project item add demo web --doc-base ./target/app.war --context-path /web
tms project item add demo dev --doc-base ./target/webapp --context-path /dev
tms run demo --dry-run
tms run demo -a
```

## 命令

| 命令 | 说明 |
|------|------|
| `tms init` | 初始化配置目录 |
| `tms config show\|path\|validate\|sample` | 查看、校验与生成配置 |
| `tms project list\|add\|remove\|show\|edit\|enable\|disable` | 项目管理 |
| `tms project item list\|add\|remove <project>` | 子项管理 |
| `tms jdk\|tomcat list\|add\|remove\|default\|info\|detect\|bind` | JDK / Tomcat 管理（`tomcat` 另有 `ports`） |
| `tms run <project>` | 启动项目 |
| `tms stop [project]` / `status` / `logs [project] [-f]` | 实例管理与观测 |
| `tms clean <project>\|-a` / `doctor` | 清理缓存 / 环境诊断 |
| `tms completion <shell>` | 生成补全脚本 |

`project`、`project item`、`jdk`、`tomcat` 的 `list`/`remove` 分别支持 `ls`/`rm` 别名。

`run` 选项：`-a` 全部、`-i <item>` 指定子项、`-d` 调试、`-b` 后台、`--http-port/--server-port/--jpda-port` 端口覆盖、`--dry-run` 预览。

全局选项：`-c/--config`、`--json`、`--plain`、`--no-color`、`-y/--yes`、`-v/--verbose`、`-q/--quiet`。

## 配置

目录随构建模式变化：debug 用 `.dev/config` 与 `.dev/cache`；release 用 dirs 提供的 XDG 目录（Linux 默认 `$HOME/.config/tms`、`$HOME/.cache/tms`）。

配置文件：`config.toml`（全局默认值）、`registry.toml`（JDK/Tomcat 注册表）、`projects.toml`（项目与子项，可在 `projects.d/` 拆分）。`tms config sample` 输出示例。

项目级 JVM 参数在 `[[project]]` 下配置，启动/调试时注入 `CATALINA_OPTS`：

```toml
[[project]]
name = "demo"
jvm_opts = "-Xms256m -Xmx512m -Dfile.encoding=UTF-8"
```

调试模式（`-d`）会在 `jvm_opts` 后追加 JPDA 参数，因此不要在 `jvm_opts` 中重复配置 `-agentlib:jdwp`。可用 `tms project show demo` 查看，`tms run demo --dry-run` 预览最终值。

## 部署源

`doc_base` 为 war 文件时 `reloadable` 默认关闭，为已编译目录时默认开启（`WEB-INF/classes` 变化后自动重载）。部署源不复制进 Tomcat，`server.xml` 的 `Context docBase` 直接指向原路径。

注册时即校验完整性：`jdk add` 检查 `bin/java` 并探测版本，`tomcat add` 检查 `bin/catalina` 与 `conf/server.xml`，`item add` 校验 `doc_base`、`context-path` 格式与唯一性。启动前只做运行时校验（端口占用、重复实例），避免等 Tomcat 初始化后才发现配置问题。

## 退出码

0 成功 / 1 一般错误 / 2 用法错误 / 3 配置错误 / 4 资源不存在。

## 构建

```shell
cargo build --release && cargo test && cargo clippy --all-targets
```
