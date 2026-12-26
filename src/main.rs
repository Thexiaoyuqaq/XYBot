use std::io::IsTerminal;
use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};
use xybot::app::App;
use xybot::config::{Config, ConnectionMode};

#[derive(Parser)]
#[command(
    name = "xybot",
    version,
    about = "现代异步 OneBot v11 机器人框架（单 WebSocket）"
)]
struct Cli {
    #[arg(long, short, global = true)]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    Init {
        #[arg(long)]
        template: bool,
    },

    Check,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let path = cli.config.unwrap_or_else(Config::default_path);

    match cli.command {
        Some(Command::Init { template }) => {
            if path.exists() {
                println!(
                    "配置已存在，未覆盖: {}（如需重新生成请先删除，或用 --config 指定其它路径）",
                    path.display()
                );
                return Ok(());
            }
            if template || !std::io::stdin().is_terminal() {
                Config::write_default(&path).await?;
                println!("已生成配置模板: {}", path.display());
                println!("请编辑该文件后运行 `xybot`（配置项说明见 README.md）");
            } else {
                xybot::setup::wizard(&path).await?;
            }
            Ok(())
        }
        Some(Command::Check) => {
            let config = Config::load(&path).await?;
            println!("配置有效: {}", path.display());
            match config.connection.mode {
                ConnectionMode::Forward => {
                    let mut url = config.connection.forward_url()?;
                    url.set_query(None);
                    println!("连接模式: 正向 ws（{}）", url);
                }
                ConnectionMode::Reverse => {
                    println!(
                        "连接模式: 反向 ws 监听 {} 路径 {}",
                        config.connection.reverse.bind, config.connection.reverse.path
                    );
                }
            }
            println!("出站消息格式: {:?}", config.connection.message_format);
            println!(
                "API 超时: {}ms  并发上限: {}",
                config.api.timeout_ms, config.api.max_concurrent
            );
            Ok(())
        }
        None => {
            App::builder().config_path(path).run().await?;
            Ok(())
        }
    }
}
