# 开发指南

[返回 README](../README.md) · [架构设计](architecture.md)

## 项目布局

```text
new/
├─ Cargo.toml
├─ README.md
├─ .gitignore
├─ config/
│  └─ Bot/
│     └─ xybot.example.toml      配置模板（编译时 include_str! 嵌入）
├─ docs/                         本文档目录
├─ examples/
│  ├─ ping_bot.rs                内嵌声明式示例（App::builder）
│  └─ plugin_template/           外部插件模板工程（cdylib）
│     ├─ Cargo.toml
│     └─ src/lib.rs
├─ tests/
│  └─ end_to_end.rs              本地模拟协议端集成测试
├─ tools/
│  └─ generate_snowluma.mjs      SnowLuma 动作目录生成器
└─ src/
   ├─ main.rs                    命令行入口（clap）
   ├─ lib.rs                     库入口与模块导出
   ├─ app.rs                     App / AppBuilder 组装与生命周期
   ├─ config.rs                  配置结构与校验
   ├─ setup.rs                   首次运行交互引导
   ├─ logging.rs                 tracing 初始化
   ├─ error.rs                   错误类型
   ├─ transport.rs               WebSocket 连接与下行分流
   ├─ api.rs                     API 调用与流式响应
   ├─ bot.rs                     Bot 门面
   ├─ message.rs                 Message DSL
   ├─ event.rs                   EventBus / EventContext / EventPump
   ├─ event/types.rs             事件类型定义
   ├─ plugin.rs                  Plugin trait / PluginManager / PluginContext
   ├─ external.rs                外部插件 ABI、加载器与插件侧 SDK
   ├─ onebot/
   │  ├─ mod.rs
   │  ├─ message.rs              Segment / ForwardMessage / CQ
   │  ├─ action.rs               类型化动作（ApiAction）
   │  ├─ response.rs             ApiResponse 解析
   │  ├─ model.rs                响应/事件共用模型
   │  └─ event.rs                反序列化辅助
   └─ snowluma/
      ├─ mod.rs
      ├─ catalog.rs               生成的动作目录（勿手工编辑）
      └─ files.rs                 文件流上传/下载
```

## 常用命令

```bash
cargo check --all-targets                    # 编译检查（含测试与示例）
cargo test                                   # 单元测试
cargo test --test end_to_end                 # 集成测试（本地模拟协议端）
cargo run --example ping_bot                 # 内嵌声明式示例
cargo run -- init --template                 # 生成默认配置模板
cargo run -- check                           # 校验配置
```

## 测试说明

- 单元测试分布于各模块的 `#[cfg(test)]`：消息段与 CQ 编解码、响应信封分类、动作参数与解码、配置校验与 URL 规范化、命令匹配、事件总线（订阅/中间件/等待）、插件目录与配置合并、外部插件 ABI 往返、流式帧分流、文件流校验等
- `tests/end_to_end.rs` 启动本地 WebSocket 模拟协议端（`tokio-tungstenite`）并驱动完整的 `App`：
  - 正向：下发群消息事件 → 类型化处理器 → 回复动作上行 → `echo` 回执解析
  - 反向：握手校验（409 重复会话、400 缺少角色头、401 错误令牌）与事件/动作复用同一连接
  - 未连接 / 超时错误分类
  - 流式多帧响应直至终止帧
- 集成测试把插件目录、配置根与数据根指向临时目录，避免污染项目目录

## 修改 SnowLuma 动作目录

`src/snowluma/catalog.rs` 由 `tools/generate_snowluma.mjs` 生成（需要 Node.js）。SDK 更新后：

```bash
node tools/generate_snowluma.mjs
node tools/generate_snowluma.mjs --check
```

生成器读取默认路径 `../sdk`（也可传 SDK 路径参数），校验：

- `SNOWLUMA_ACTIONS`（`src/actions.ts`）与 `SnowLumaActionMap`（`src/types/actions.ts`）的键集合一致
- 流式动作（`src/types/streaming.ts` 的 `SnowLumaStreamAction`，展开 `DownloadStreamAction`）全部存在于目录中
- 无重复动作名；生成的常量名唯一
- 输出按字典序排序，`action_descriptor` 使用二分查找

生成结果不包含注释，类型化动作在 `src/onebot/action.rs` 中手工维护。

## 构建外部插件模板

```bash
cargo build --release --manifest-path examples/plugin_template/Cargo.toml
mkdir -p plugins
cp examples/plugin_template/target/release/example_plugin.dll plugins/
```

模板工程不在根 `Cargo.toml` 的 workspace 中，单独构建；修改 `xybot` 后需重新构建插件以匹配 ABI。新增插件时可复制 `examples/plugin_template/` 作为起点，并修改 `[package].name` 与插件 `info().name`。

## 扩展点

| 需求 | 方式 |
| --- | --- |
| 增加自动化行为/命令（不写插件） | `App::builder().on::<P>(..)` / `.command(..)` / `.middleware(..)` / `.setup(|bus, bot| ..)` |
| 分发外部插件 | 编译 cdylib 放入 `plugins/`，配置 `[plugins]` 开关 |
| 嵌入进程内插件 | 实现 `xybot::plugin::Plugin`，使用 `App::builder().plugin(instance)` |
| 增加协议端扩展动作 | 实现 `ApiAction` trait，或用 `Action::custom` / `Bot::call_custom` |
| 接收全部原始事件 | `bus.on_any(|ctx, envelope| ..)` 或 `bus.on::<OtherEvent>` |
| 事件等待 | `bus.wait_for(predicate)` |

## CI 与手动构建

`.github/workflows/` 提供两套工作流：

| 工作流 | 触发方式 | 内容 |
| --- | --- | --- |
| `ci.yml` | push 到 `main`、pull request、手动触发 | `cargo fmt --all -- --check` 格式检查；`cargo check --locked --all-targets` 与 `cargo clippy --locked --all-targets -- -D warnings` 代码/bug 检查（Ubuntu、Windows）；`cargo test --locked --all-targets` 与 `cargo test --locked --doc`（Ubuntu、Windows） |
| `build.yml` | 手动触发（`workflow_dispatch`） | 选择目标 `both` / `windows-x64` / `linux-x64` 与配置 `release` / `debug`；分别构建 `x86_64-pc-windows-msvc` 与 `x86_64-unknown-linux-gnu`，上传制品 `xybot-windows-x64-<profile>` / `xybot-linux-x64-<profile>`（含可执行文件、`config/Bot/xybot.example.toml`、`README.md`） |

手动构建步骤：仓库 **Actions** → **Manual Build** → **Run workflow** → 选择构建目标与配置 → 运行，结束后在对应运行记录的 Artifacts 中下载制品。

本地复现 CI 检查：

```bash
cargo fmt --all -- --check
cargo check --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo test --locked --doc
```

## 代码约定

- 所有源文件不包含注释（包括文档注释），说明集中在 `docs/` 与 `README.md`
- 公开 API 通过 `pub` 导出并由 `src/lib.rs` 统一再导出常用类型
- 错误使用 `crate::Error`（外部插件钩子与嵌入插件钩子返回 `anyhow::Result`）
- 异步优先：事件处理器、`Api`、`Transport` 均为 `async`；外部插件 FFI 边界在 `spawn_blocking` 中运行
