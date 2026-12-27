# 快速开始

[返回 README](../README.md) · [配置参考](configuration.md) · [外部插件](plugins.md)

## 前置条件

- Rust **1.89+**（edition 2024）
- 一个 OneBot v11 协议端，例如 [SnowLuma](https://github.com/SnowLuma/SnowLuma)（默认 WebSocket 端口 `3001`）

## 构建与运行

```bash
cargo build --release
cargo run --release
```

可执行文件 `xybot` 支持以下命令：

| 命令 | 说明 |
| --- | --- |
| `xybot [--config <path>]` | 以默认方式运行机器人；配置文件缺失时进入初始化引导 |
| `xybot init [--template]` | 生成配置文件（交互引导；`--template` 直接写入默认模板） |
| `xybot check` | 校验配置并打印解析后的连接信息 |

`-c` / `--config` 为全局参数，用于指定配置文件路径；不指定时使用 `XYBOT_CONFIG` 环境变量，否则使用默认路径 `config/Bot/xybot.toml`。

## 首次运行交互引导

当配置文件不存在、标准输入为交互式终端且未使用 `--template` 时，会进入引导并依次询问：

1. **连接方式**
   - 正向 WebSocket：本程序主动连接协议端（SnowLuma 默认 `ws://127.0.0.1:3001/`）
   - 反向 WebSocket：本程序监听端口，由协议端主动拨入
2. **连接参数**
   - 正向：协议端 WebSocket 地址、访问令牌 `access_token`（可空）、令牌传递方式（URL 查询参数 / `Authorization: Bearer` 头）
   - 反向：监听地址 `host:port`、WebSocket 路径、访问令牌（绑定非回环地址时必填）、账号白名单 `self_id`
3. **出站消息格式**：`segments`（JSON 段数组，推荐）或 `cq`（CQ 字符串）
4. **日志级别**：`trace` / `debug` / `info` / `warn` / `error`

每项都有默认值，直接回车即可采用；非法输入（地址格式、路径、`self_id`、日志级别等）会提示原因并重新询问。完成后校验配置并写入 `config/Bot/xybot.toml`，随后继续运行。

非交互环境（管道、CI）不会阻塞等待输入，而是直接写入默认模板。

## 环境变量

| 变量 | 作用 |
| --- | --- |
| `XYBOT_CONFIG` | 覆盖默认配置文件路径 |
| `XYBOT_ACCESS_TOKEN` | 覆盖配置中的 `connection.access_token`（非空生效） |
| `XYBOT_LOG` | 覆盖日志过滤（`tracing` env-filter 语法，例如 `debug`、`info,xybot::transport=trace`） |

## 验证配置

```bash
cargo run -- check
```

输出示例：

```text
配置有效: config/Bot/xybot.toml
连接模式: 正向 ws（ws://127.0.0.1:3001/）
出站消息格式: Segments
API 超时: 30000ms  并发上限: 32
```

## 目录约定

```text
<运行目录>/
├─ config/
│  ├─ Bot/xybot.toml            机器人主配置
│  ├─ Bot/xybot.example.toml    配置模板（init --template 使用）
│  └─ <plugin_name>/config.toml 插件配置（由插件 on_load 调用 api.config.save_default 写入，已存在不覆盖）
├─ data/
│  └─ <plugin_name>/            插件数据目录（插件写入数据时按需创建）
└─ plugins/
   ├─ <name>.dll                外部插件动态库（Windows；Linux .so / macOS .dylib）
   └─ <name>/<lib>.dll           或放在同名子目录中
```

- 框架**不内置任何插件实现**；所有插件都来自运行目录的 `plugins/`。
- `plugins/` 会在启动/加载插件时自动创建；`data/<name>/` 与 `config/<name>/config.toml` 不会预先创建：数据目录在插件首次写入数据时按需创建，配置文件由插件在 `on_load` 中调用 `api.config.save_default` 序列化写入默认配置（文件已存在则不覆盖）或用户手动创建。
- 加载规则：`plugins/` 下扩展名为当前平台动态库后缀（Windows `dll`、Linux `so`、macOS `dylib`）的文件；若为子目录，则取其中排序后的第一个动态库文件。

## 下一步

- 配置含义与默认值：[configuration.md](configuration.md)
- 注册事件处理器与命令：[events.md](events.md)
- 编写外部插件：[plugins.md](plugins.md)
- 用 `Message` 构造消息：[messaging.md](messaging.md)
