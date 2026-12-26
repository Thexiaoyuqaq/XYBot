use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    #[error("配置错误: {0}")]
    Config(String),
    #[error("WebSocket 尚未连接")]
    NotConnected,
    #[error("连接错误: {0}")]
    Connection(String),
    #[error("API 调用失败 [{status}] retcode={retcode}: {message}")]
    ApiFailed {
        status: crate::onebot::response::ApiStatus,
        retcode: i32,
        message: String,
    },
    #[error("动作已被协议端异步接受 (retcode={retcode})")]
    ApiAccepted { retcode: i32 },
    #[error("API 调用超时 (echo={0})")]
    ApiTimeout(String),
    #[error("无效的 API 回执: {0}")]
    InvalidResponse(String),
    #[error("流式响应超出接收缓冲上限")]
    StreamOverflow,
    #[error("消息事件才支持 {0}")]
    NotMessage(&'static str),
    #[error("请求事件才支持 {0}")]
    NotRequest(&'static str),
    #[error("等待事件超时")]
    EventTimeout,
    #[error("事件订阅落后，错过了 {0} 条事件")]
    EventsLagged(u64),
    #[error("JSON 错误: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("插件 [{plugin}] 运行失败: {source}")]
    Plugin {
        plugin: String,
        #[source]
        source: anyhow::Error,
    },
    #[error("I/O 错误: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Other(String),
}

impl Error {
    pub fn other(message: impl Into<String>) -> Self {
        Self::Other(message.into())
    }
}
