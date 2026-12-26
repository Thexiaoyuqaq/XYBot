use std::io::IsTerminal;
use std::path::Path;

use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::config::{Config, ConnectionMode, TokenLocation};
use crate::error::{Error, Result};
use crate::message::MessageFormat;

async fn say(text: &str) {
    let mut out = tokio::io::stdout();
    let _ = out.write_all(text.as_bytes()).await;
    let _ = out.write_all(b"\n").await;
    let _ = out.flush().await;
}

async fn ask<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    label: &str,
    default: Option<&str>,
) -> Result<String> {
    let hint = match default {
        Some(value) if !value.is_empty() => format!(" [{value}]"),
        Some(_) => String::new(),
        None => String::new(),
    };
    loop {
        {
            let mut out = tokio::io::stdout();
            out.write_all(format!("{label}{hint}: ").as_bytes()).await?;
            out.flush().await?;
        }
        let mut line = String::new();
        let read = reader.read_line(&mut line).await?;
        if read == 0 {
            return match default {
                Some(value) => Ok(value.to_owned()),
                None => Err(Error::other("标准输入已结束，无法完成初始化引导")),
            };
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if let Some(value) = default {
                return Ok(value.to_owned());
            }
            say("此项为必填，请重新输入。").await;
            continue;
        }
        return Ok(trimmed.to_owned());
    }
}

async fn ask_with<R: AsyncBufRead + Unpin, T, F>(
    reader: &mut R,
    label: &str,
    default: Option<&str>,
    validate: F,
) -> Result<T>
where
    F: Fn(&str) -> std::result::Result<T, String>,
{
    loop {
        let raw = ask(reader, label, default).await?;
        match validate(&raw) {
            Ok(value) => return Ok(value),
            Err(message) => say(&format!("无效输入：{message}")).await,
        }
    }
}

async fn choose<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    title: &str,
    options: &[&str],
    default: usize,
) -> Result<usize> {
    loop {
        say(title).await;
        for (index, option) in options.iter().enumerate() {
            say(&format!("  {}. {option}", index + 1)).await;
        }
        let raw = ask(reader, "请选择", Some(&(default + 1).to_string())).await?;
        if let Ok(number) = raw.parse::<usize>()
            && (1..=options.len()).contains(&number)
        {
            return Ok(number - 1);
        }
        say("无效选择，请重新输入。").await;
    }
}

pub async fn wizard(path: &Path) -> Result<Config> {
    let mut reader = BufReader::new(tokio::io::stdin());
    wizard_with_reader(&mut reader, path).await
}

pub async fn wizard_with_reader<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    path: &Path,
) -> Result<Config> {
    say("").await;
    say("════════ xybot 初始化引导 ════════").await;
    say(&format!("未找到配置文件：{}", path.display())).await;
    say("请回答以下问题（直接回车使用括号中的默认值）。").await;
    say("").await;

    let mut config = Config::default();

    let mode = choose(
        reader,
        "连接方式：",
        &[
            "正向 WebSocket：本程序主动连接协议端（SnowLuma 默认 ws://127.0.0.1:3001/）",
            "反向 WebSocket：本程序监听端口，由协议端主动拨入（role: Universal）",
        ],
        0,
    )
    .await?;

    if mode == 0 {
        config.connection.mode = ConnectionMode::Forward;

        let url = ask_with(
            reader,
            "协议端 WebSocket 地址",
            Some("ws://127.0.0.1:3001/"),
            |raw| {
                let mut probe = Config::default();
                probe.connection.url = raw.to_owned();
                probe
                    .connection
                    .forward_url()
                    .map(|_| raw.to_owned())
                    .map_err(|error| error.to_string())
            },
        )
        .await?;
        config.connection.url = url;

        let token = ask(reader, "访问令牌 access_token（可留空）", Some("")).await?;
        if !token.is_empty() {
            config.connection.access_token = Some(token);
            let location = choose(
                reader,
                "令牌传递方式：",
                &[
                    "URL 查询参数（?access_token=…）",
                    "Authorization: Bearer 请求头",
                ],
                0,
            )
            .await?;
            config.connection.token_location = if location == 0 {
                TokenLocation::Query
            } else {
                TokenLocation::Bearer
            };
        }
    } else {
        config.connection.mode = ConnectionMode::Reverse;

        let bind = ask_with(
            reader,
            "监听地址（host:port）",
            Some("127.0.0.1:3002"),
            |raw| {
                raw.parse::<std::net::SocketAddr>()
                    .map_err(|error| format!("需要 host:port 形式（{error}）"))
            },
        )
        .await?;
        config.connection.reverse.bind = bind;

        let ws_path = ask_with(reader, "WebSocket 路径", Some("/onebot/v11/ws"), |raw| {
            if raw.starts_with('/')
                && !raw.contains(['?', '#'])
                && !raw.chars().any(char::is_whitespace)
            {
                Ok(raw.to_owned())
            } else {
                Err("路径必须以 / 开头，且不含空白、? 或 #".into())
            }
        })
        .await?;
        config.connection.reverse.path = ws_path;

        let mut token = ask(
            reader,
            "访问令牌 access_token（可留空；绑定非回环地址时必填）",
            Some(""),
        )
        .await?;
        if token.is_empty() && !config.connection.reverse.bind.ip().is_loopback() {
            say("绑定非回环地址时必须设置访问令牌。").await;
            token = ask(reader, "访问令牌 access_token（必填）", None).await?;
        }
        config.connection.access_token = (!token.is_empty()).then_some(token);

        let self_id = ask_with(
            reader,
            "账号白名单 self_id（可留空表示不限制）",
            Some(""),
            |raw| {
                if raw.is_empty() {
                    return Ok(None);
                }
                match raw.parse::<i64>() {
                    Ok(id) if id > 0 => Ok(Some(id)),
                    _ => Err("self_id 必须是正整数".into()),
                }
            },
        )
        .await?;
        config.connection.reverse.self_id = self_id;
    }

    let format = choose(
        reader,
        "出站消息格式：",
        &[
            "JSON 段数组 segments（推荐，支持结构化扩展）",
            "CQ 字符串 cq（兼容模式，结构化内容会报错）",
        ],
        0,
    )
    .await?;
    config.connection.message_format = if format == 0 {
        MessageFormat::Segments
    } else {
        MessageFormat::Cq
    };

    let level = ask_with(
        reader,
        "日志级别（trace/debug/info/warn/error）",
        Some("info"),
        |raw| {
            let lower = raw.to_ascii_lowercase();
            if ["trace", "debug", "info", "warn", "error"].contains(&lower.as_str()) {
                Ok(lower)
            } else {
                Err("可选值：trace / debug / info / warn / error".into())
            }
        },
    )
    .await?;
    config.logging.level = level;

    config.validate()?;
    config.save(path).await?;

    say("").await;
    say(&format!("✓ 配置已保存：{}", path.display())).await;
    say("下一步：").await;
    match config.connection.mode {
        ConnectionMode::Forward => {
            say(&format!(
                "  1. 启动协议端（如 SnowLuma），确保其 WebSocket 服务监听 {}",
                config
                    .connection
                    .forward_url()
                    .map(|mut url| {
                        url.set_query(None);
                        url.to_string()
                    })
                    .unwrap_or_default()
            ))
            .await;
            say("  2. 程序将继续运行并自动连接；按 Ctrl+C 退出").await;
        }
        ConnectionMode::Reverse => {
            say(&format!(
                "  1. 在协议端配置 wsClients 指向 ws://{}{}（role: Universal）",
                config.connection.reverse.bind, config.connection.reverse.path
            ))
            .await;
            say("  2. 程序正在监听，协议端拨入后即开始收发；按 Ctrl+C 退出").await;
        }
    }
    say("提示：之后可编辑该配置文件，或用 `xybot check` 校验配置。").await;
    say("").await;

    Ok(config)
}

pub async fn ensure_config(path: &Path, interactive: bool) -> Result<Config> {
    if path.exists() {
        return Config::load(path).await;
    }
    if interactive && std::io::stdin().is_terminal() {
        wizard(path).await
    } else {
        Config::write_default(path).await?;
        tracing::info!(path = %path.display(), "已生成默认配置模板");
        Config::load(path).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::BufReader;

    fn reader(input: &'static str) -> BufReader<std::io::Cursor<&'static str>> {
        BufReader::new(std::io::Cursor::new(input))
    }

    fn temp_path(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("xybot-wizard-{}-{tag}.toml", std::process::id()))
    }

    #[tokio::test]
    async fn default_answers_produce_valid_forward_config() {
        let path = temp_path("forward-defaults");
        let _ = std::fs::remove_file(&path);

        let mut input = reader(
            "


",
        );
        let config = wizard_with_reader(&mut input, &path).await.unwrap();
        assert_eq!(config.connection.mode, ConnectionMode::Forward);
        assert_eq!(config.connection.url, "ws://127.0.0.1:3001/");
        assert!(config.connection.access_token.is_none());
        assert_eq!(config.connection.message_format, MessageFormat::Segments);
        assert_eq!(config.logging.level, "info");
        let loaded = Config::load(&path).await.unwrap();
        assert_eq!(loaded.connection.url, config.connection.url);
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn invalid_answers_are_reprompted_and_reverse_mode_config_saved() {
        let path = temp_path("reverse");
        let _ = std::fs::remove_file(&path);
        let input = [
            "2",
            "not-an-address",
            "127.0.0.1:4111",
            "bad-path",
            "/onebot/v11/ws",
            "secret-token",
            "abc",
            "10001",
            "2",
            "verbose",
            "debug",
        ]
        .join(
            "
",
        ) + "
";
        let mut input = reader(Box::leak(input.into_boxed_str()));
        let config = wizard_with_reader(&mut input, &path).await.unwrap();
        assert_eq!(config.connection.mode, ConnectionMode::Reverse);
        assert_eq!(config.connection.reverse.bind.to_string(), "127.0.0.1:4111");
        assert_eq!(config.connection.reverse.path, "/onebot/v11/ws");
        assert_eq!(
            config.connection.access_token.as_deref(),
            Some("secret-token")
        );
        assert_eq!(config.connection.reverse.self_id, Some(10001));
        assert_eq!(config.connection.message_format, MessageFormat::Cq);
        assert_eq!(config.logging.level, "debug");
        let loaded = Config::load(&path).await.unwrap();
        assert_eq!(loaded.connection.reverse.self_id, Some(10001));
        assert_eq!(
            loaded.connection.access_token.as_deref(),
            Some("secret-token")
        );
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn invalid_url_is_reprompted_with_token_location_choice() {
        let path = temp_path("forward-token");
        let _ = std::fs::remove_file(&path);
        let input = [
            "1",
            "not a url",
            "ws://127.0.0.1:4000/ws",
            "tok",
            "2",
            "1",
            "info",
        ]
        .join(
            "
",
        ) + "
";
        let mut input = reader(Box::leak(input.into_boxed_str()));
        let config = wizard_with_reader(&mut input, &path).await.unwrap();
        assert_eq!(config.connection.url, "ws://127.0.0.1:4000/ws");
        assert_eq!(config.connection.access_token.as_deref(), Some("tok"));
        assert_eq!(config.connection.token_location, TokenLocation::Bearer);
        let _ = std::fs::remove_file(&path);
    }
}
