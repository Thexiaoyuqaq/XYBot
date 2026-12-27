# xybot

现代异步的 **OneBot v11** QQ 机器人框架（Rust），面向 [SnowLuma](https://github.com/SnowLuma/SnowLuma) 等协议端，单一 WebSocket 通道同时承载事件下行与 API 上行。

- **单一 WebSocket**：正向连接或反向监听（`Universal` 单连接），废除 HTTP；`echo` 关联回执，支持 SnowLuma 流式多帧响应
- **零 CQ 手写**：`Message::new().text(..).mention(..).image(..)` 链式构造，默认输出 JSON 段数组
- **强类型事件**：OneBot v11 与 SnowLuma 扩展事件反序列化为 `Event` 枚举，保留完整原始帧
- **类型化动作**：72 个 `ApiAction`（动作名 + 参数 + 响应类型 + 解码），任意扩展动作可走原始 JSON
- **事件注册**：类型化订阅、按种类订阅、通配订阅、中间件、命令匹配、事件等待、处理器超时
- **控制台事件日志**：默认按 `[群聊][消息]`、`[群聊][事件]`、`[好友][消息]`、`[好友][事件]`、`[系统][生命周期]` 等标签输出可读事件日志，可通过 `logging.event_log` 关闭
- **外部插件**：插件是位于 `plugins/` 的独立动态库，无内置插件；`data/<name>/` 在插件首次写入数据时按需创建，配置文件由插件在 `on_load` 中调用 `api.config.save_default` 序列化默认配置按需生成（已存在不覆盖）
- **SnowLuma 集成**：官方 SDK 2.4.2 的 230 个动作名目录（可生成校验）与文件流上传/下载辅助

## 文档

| 文档 | 内容 |
| --- | --- |
| [快速开始](docs/getting-started.md) | 构建运行、首次运行交互引导、CLI、目录结构 |
| [配置参考](docs/configuration.md) | 全部配置字段、默认值与校验规则、环境变量 |
| [架构设计](docs/architecture.md) | 模块划分、事件与动作数据流、生命周期与并发模型 |
| [事件](docs/events.md) | 事件类型与载荷字段、`EventBus` 注册、中间件、命令、等待 |
| [消息构造](docs/messaging.md) | `Message` DSL、消息段、CQ 规则、合并转发 |
| [API 与 Bot 门面](docs/api.md) | `Api` 调用层、类型化动作、`Bot` 方法、错误分类、流式响应 |
| [外部插件](docs/plugins.md) | 插件 ABI、`ExternalPlugin`、模块化 `PluginApi`（`config`/`data`/`group`/`message` 等）、配置与数据目录 |
| [SnowLuma 集成](docs/snowluma.md) | 与官方 SDK 对应关系、反向 WebSocket、动作目录、文件流 |
| [开发指南](docs/development.md) | 测试、动作目录生成、插件模板构建、项目布局 |

## 快速开始

```bash
cargo run --release
```

首次运行且 `config/Bot/xybot.toml` 不存在时，交互式终端会进入初始化引导，询问连接方式、地址、令牌、消息格式与日志级别，随后写入配置并开始运行。

```bash
cargo run -- init              # 手动触发初始化引导
cargo run -- init --template   # 不交互，直接写入默认模板
cargo run -- check             # 校验配置并显示连接信息
```

## 目录约定

```text
<运行目录>/
├─ config/
│  ├─ Bot/xybot.toml            机器人主配置
│  ├─ Bot/xybot.example.toml    配置模板
│  └─ <plugin_name>/config.toml 插件配置（由插件 on_load 中的 api.config.save_default 生成或手动创建，不存在则不会自动生成）
├─ data/
│  └─ <plugin_name>/            插件数据目录（插件写入数据时按需创建）
└─ plugins/
   ├─ <name>.dll                外部插件动态库（Linux .so / macOS .dylib）
   └─ <name>/<lib>.dll
```

## 最小示例

```rust
use xybot::app::App;
use xybot::event::GroupMessageEvent;
use xybot::message::Message;

#[tokio::main]
async fn main() -> xybot::Result<()> {
    App::builder()
        .on::<GroupMessageEvent, _, _>(|ctx, event| async move {
            if event.text().trim() == "ping" {
                ctx.reply(Message::from_text("pong")).await?;
            }
            Ok(())
        })
        .run()
        .await
}
```

## 许可

[CC0 1.0 Universal](LICENSE)
