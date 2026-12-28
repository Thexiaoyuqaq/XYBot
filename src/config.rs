use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use url::Url;

use crate::error::{Error, Result};
use crate::message::MessageFormat;

pub const DEFAULT_CONFIG: &str = include_str!("../config/Bot/xybot.example.toml");

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub connection: ConnectionConfig,
    pub api: ApiConfig,
    pub events: EventsConfig,
    pub logging: LoggingConfig,
    pub plugins: PluginsConfig,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionMode {
    #[default]
    Forward,
    Reverse,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TokenLocation {
    #[default]
    Query,
    Bearer,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ConnectionConfig {
    pub mode: ConnectionMode,
    pub url: String,
    pub access_token: Option<String>,
    pub token_location: TokenLocation,
    pub message_format: MessageFormat,
    pub connect_timeout_ms: u64,
    pub write_timeout_ms: u64,

    pub heartbeat_interval_ms: u64,

    pub idle_timeout_ms: u64,
    pub max_message_bytes: usize,
    pub reverse: ReverseConfig,
    pub reconnect: ReconnectConfig,
}

impl Default for ConnectionConfig {
    fn default() -> Self {
        Self {
            mode: ConnectionMode::Forward,
            url: "ws://127.0.0.1:3001/".into(),
            access_token: None,
            token_location: TokenLocation::Query,
            message_format: MessageFormat::Segments,
            connect_timeout_ms: 10_000,
            write_timeout_ms: 10_000,
            heartbeat_interval_ms: 15_000,
            idle_timeout_ms: 45_000,
            max_message_bytes: 16 * 1024 * 1024,
            reverse: ReverseConfig::default(),
            reconnect: ReconnectConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReverseConfig {
    pub bind: SocketAddr,
    pub path: String,
    pub self_id: Option<i64>,
}

impl Default for ReverseConfig {
    fn default() -> Self {
        Self {
            bind: (Ipv4Addr::LOCALHOST, 3002).into(),
            path: "/onebot/v11/ws".into(),
            self_id: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReconnectConfig {
    pub enabled: bool,

    pub max_attempts: u32,
    pub initial_delay_ms: u64,
    pub max_delay_ms: u64,

    pub stable_after_ms: u64,
}

impl Default for ReconnectConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_attempts: 0,
            initial_delay_ms: 1_000,
            max_delay_ms: 30_000,
            stable_after_ms: 10_000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ApiConfig {
    pub timeout_ms: u64,
    pub max_concurrent: usize,
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            timeout_ms: 30_000,
            max_concurrent: 32,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EventsConfig {
    pub queue_capacity: usize,
    pub max_frame_bytes: usize,
    pub max_concurrent: usize,
    pub handler_timeout_ms: u64,
    pub shutdown_grace_ms: u64,
    pub heartbeats: bool,
}

impl Default for EventsConfig {
    fn default() -> Self {
        Self {
            queue_capacity: 128,
            max_frame_bytes: 256 * 1024,
            max_concurrent: 16,
            handler_timeout_ms: 30_000,
            shutdown_grace_ms: 5_000,
            heartbeats: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LoggingConfig {
    pub level: String,
    pub pretty: bool,
    pub event_log: bool,
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            level: "info".into(),
            pretty: false,
            event_log: true,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PluginsConfig {
    pub directory: String,
    pub config_root: String,
    pub data_root: String,
    pub enable_all: bool,
    pub enabled: Vec<String>,
    pub disabled: Vec<String>,
    pub hook_timeout_ms: u64,
    pub dispatch_timeout_ms: u64,
    pub lock_timeout_ms: u64,
    pub call_timeout_ms: u64,
    pub queue_capacity: usize,
    pub settings: BTreeMap<String, toml::Value>,
}

impl Default for PluginsConfig {
    fn default() -> Self {
        Self {
            directory: "plugins".into(),
            config_root: "config".into(),
            data_root: "data".into(),
            enable_all: true,
            enabled: Vec::new(),
            disabled: Vec::new(),
            hook_timeout_ms: 10_000,
            dispatch_timeout_ms: 25_000,
            lock_timeout_ms: 2_000,
            call_timeout_ms: 8_000,
            queue_capacity: 64,
            settings: BTreeMap::new(),
        }
    }
}

impl Config {
    pub fn default_path() -> PathBuf {
        std::env::var_os("XYBOT_CONFIG")
            .map(PathBuf::from)
            .unwrap_or_else(|| "config/Bot/xybot.toml".into())
    }

    pub async fn load(path: &Path) -> Result<Self> {
        let source = tokio::fs::read_to_string(path)
            .await
            .map_err(|error| Error::Config(format!("读取 {} 失败: {error}", path.display())))?;
        let mut config = Self::parse(&source)?;
        if let Ok(token) = std::env::var("XYBOT_ACCESS_TOKEN") {
            config.connection.access_token = (!token.is_empty()).then_some(token);
        }
        config.validate()?;
        Ok(config)
    }

    pub fn parse(source: &str) -> Result<Self> {
        toml::from_str(source).map_err(|error| Error::Config(error.message().to_owned()))
    }

    pub async fn write_default(path: &Path) -> Result<()> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            tokio::fs::create_dir_all(parent).await?;
        }
        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .await?;
        file.write_all(DEFAULT_CONFIG.as_bytes()).await?;
        file.flush().await?;
        Ok(())
    }

    pub async fn load_or_create(path: &Path) -> Result<Self> {
        match Self::write_default(path).await {
            Ok(()) => tracing::info!(path = %path.display(), "已生成默认配置"),
            Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        Self::load(path).await
    }

    pub async fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            tokio::fs::create_dir_all(parent).await?;
        }
        let body = toml::to_string_pretty(self)
            .map_err(|error| Error::Config(format!("无法序列化配置: {error}")))?;
        tokio::fs::write(path, body).await?;
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        let c = &self.connection;
        if c.mode == ConnectionMode::Forward {
            c.forward_url()?;
        } else {
            let reverse = &c.reverse;
            if !reverse.path.starts_with('/')
                || reverse.path.contains(['?', '#'])
                || reverse.path.chars().any(char::is_whitespace)
            {
                return Err(Error::Config(
                    "connection.reverse.path 必须是有效的绝对 WebSocket 路径".into(),
                ));
            }
            if reverse.self_id.is_some_and(|id| id <= 0) {
                return Err(Error::Config(
                    "connection.reverse.self_id 必须大于 0".into(),
                ));
            }
            if !reverse.bind.ip().is_loopback() && c.token().is_none() {
                return Err(Error::Config(
                    "反向 WebSocket 绑定非回环地址时必须配置访问令牌".into(),
                ));
            }
        }
        if c.reconnect.initial_delay_ms == 0
            || c.reconnect.max_delay_ms < c.reconnect.initial_delay_ms
        {
            return Err(Error::Config(
                "重连退避应满足 0 < initial_delay_ms <= max_delay_ms".into(),
            ));
        }
        if !(1024..=1024 * 1024 * 1024).contains(&c.max_message_bytes) {
            return Err(Error::Config(
                "connection.max_message_bytes 必须在 1 KiB 到 1 GiB 之间".into(),
            ));
        }
        for (name, value, max) in [
            ("api.max_concurrent", self.api.max_concurrent, 4096),
            ("events.queue_capacity", self.events.queue_capacity, 65536),
            ("events.max_concurrent", self.events.max_concurrent, 4096),
            (
                "events.max_frame_bytes",
                self.events.max_frame_bytes,
                c.max_message_bytes,
            ),
        ] {
            if !(1..=max).contains(&value) {
                return Err(Error::Config(format!("{name} 必须在 1 到 {max} 之间")));
            }
        }
        for (name, value) in [
            ("connection.connect_timeout_ms", c.connect_timeout_ms),
            ("connection.write_timeout_ms", c.write_timeout_ms),
            ("api.timeout_ms", self.api.timeout_ms),
            ("events.handler_timeout_ms", self.events.handler_timeout_ms),
            ("plugins.hook_timeout_ms", self.plugins.hook_timeout_ms),
            (
                "plugins.dispatch_timeout_ms",
                self.plugins.dispatch_timeout_ms,
            ),
            ("plugins.lock_timeout_ms", self.plugins.lock_timeout_ms),
            ("plugins.call_timeout_ms", self.plugins.call_timeout_ms),
        ] {
            if value == 0 {
                return Err(Error::Config(format!("{name} 必须大于 0")));
            }
        }
        if !(1..=65_536).contains(&self.plugins.queue_capacity) {
            return Err(Error::Config(
                "plugins.queue_capacity 必须在 1 到 65536 之间".into(),
            ));
        }
        Ok(())
    }

    pub fn api_timeout(&self) -> Duration {
        Duration::from_millis(self.api.timeout_ms)
    }
}

impl ConnectionConfig {
    pub(crate) fn token(&self) -> Option<&str> {
        self.access_token
            .as_deref()
            .filter(|token| !token.is_empty())
    }

    pub fn forward_url(&self) -> Result<Url> {
        let mut url = Url::parse(&self.url)
            .map_err(|_| Error::Config("connection.url 不是有效 URL".into()))?;
        if !matches!(url.scheme(), "ws" | "wss")
            || url.host().is_none()
            || url.fragment().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(Error::Config(
                "connection.url 必须是无用户信息或片段的 ws:// 或 wss:// 地址".into(),
            ));
        }
        if let (TokenLocation::Query, Some(token)) = (self.token_location, self.token()) {
            let has_token = url.query_pairs().any(|(key, _)| key == "access_token");
            if !has_token {
                url.query_pairs_mut().append_pair("access_token", token);
            }
        }
        Ok(url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_template_parses_and_validates() {
        let config = Config::parse(DEFAULT_CONFIG).unwrap();
        config.validate().unwrap();
        assert_eq!(config.connection.url, "ws://127.0.0.1:3001/");
        assert_eq!(config.plugins.directory, "plugins");
        assert_eq!(config.plugins.config_root, "config");
        assert_eq!(config.plugins.data_root, "data");
    }

    #[test]
    fn query_token_is_encoded_and_existing_parameter_is_respected() {
        let mut config = ConnectionConfig {
            access_token: Some("a +&/?".into()),
            ..ConnectionConfig::default()
        };
        let url = config.forward_url().unwrap();
        assert_eq!(url.query_pairs().next().unwrap().1, "a +&/?");
        config.url.push_str("?access_token=existing");
        assert_eq!(
            config.forward_url().unwrap().query().unwrap(),
            "access_token=existing"
        );
    }
}
