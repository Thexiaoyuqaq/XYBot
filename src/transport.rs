use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use dashmap::DashMap;
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use subtle::ConstantTimeEq;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot, watch};
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, accept_hdr_async_with_config, connect_async_with_config,
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::config::{Config, ConnectionMode, TokenLocation};
use crate::error::{Error, Result};
use crate::onebot::action::Action;
use crate::onebot::response::ApiResponse;

pub(crate) type WsStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub(crate) enum Pending {
    Single(oneshot::Sender<Result<ApiResponse>>),

    Stream(StreamPending),
}

pub(crate) struct StreamPending {
    action: String,
    tx: mpsc::Sender<Result<ApiResponse>>,
    overflow: Arc<AtomicBool>,
    max_buffer_bytes: usize,
}

pub(crate) type PendingTable = Arc<DashMap<String, Pending>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    Connecting,
    Connected,
    Disconnected,
}

enum Command {
    Send(String),
}

struct Shared {
    pending: PendingTable,
    state: watch::Sender<LinkState>,
    events: mpsc::Sender<Arc<Value>>,
    dropped: Arc<AtomicU64>,
    cancel: CancellationToken,

    active: AtomicBool,
}

impl Shared {
    fn set_state(&self, state: LinkState) {
        let _ = self.state.send_replace(state);
    }
}

#[derive(Clone)]
pub struct Transport {
    commands: mpsc::UnboundedSender<Command>,
    shared: Arc<Shared>,
}

impl Transport {
    pub async fn start(config: Config, events: mpsc::Sender<Arc<Value>>) -> Result<Self> {
        let pending: PendingTable = Arc::new(DashMap::new());
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (state_tx, _) = watch::channel(LinkState::Disconnected);
        let shared = Arc::new(Shared {
            pending,
            state: state_tx,
            events,
            dropped: Arc::new(AtomicU64::new(0)),
            cancel: CancellationToken::new(),
            active: AtomicBool::new(false),
        });

        match config.connection.mode {
            ConnectionMode::Forward => {
                tokio::spawn(supervisor_forward(config, cmd_rx, shared.clone()));
            }
            ConnectionMode::Reverse => {
                let addr = config.connection.reverse.bind;
                let listener = TcpListener::bind(addr)
                    .await
                    .map_err(|e| Error::Config(format!("反向 WebSocket 监听 {addr} 失败: {e}")))?;
                tracing::info!(%addr, path = %config.connection.reverse.path, "反向 WebSocket 监听已启动");
                let (session_tx, session_rx) = mpsc::channel::<WsStream>(1);
                tokio::spawn(accept_loop(
                    listener,
                    config.clone(),
                    session_tx,
                    shared.clone(),
                ));
                tokio::spawn(supervisor_reverse(
                    config,
                    cmd_rx,
                    session_rx,
                    shared.clone(),
                ));
            }
        }

        Ok(Self {
            commands: cmd_tx,
            shared,
        })
    }

    pub fn state(&self) -> LinkState {
        *self.shared.state.borrow()
    }

    pub(crate) fn forget(&self, echo: &str) {
        self.shared.pending.remove(echo);
    }

    pub(crate) fn pending_table(&self) -> PendingTable {
        self.shared.pending.clone()
    }

    pub fn watch_state(&self) -> watch::Receiver<LinkState> {
        self.shared.state.subscribe()
    }

    pub fn is_connected(&self) -> bool {
        self.state() == LinkState::Connected
    }

    pub fn dropped_events(&self) -> u64 {
        self.shared.dropped.load(Ordering::Relaxed)
    }

    pub fn close(&self) {
        self.shared.cancel.cancel();
        fail_pending(&self.shared.pending, "连接已关闭");
    }

    pub(crate) fn send_request(
        &self,
        mut action: Action,
    ) -> Result<(String, oneshot::Receiver<Result<ApiResponse>>)> {
        if !self.is_connected() {
            return Err(Error::NotConnected);
        }
        let echo = Uuid::new_v4().simple().to_string();
        action.echo = Some(echo.clone());
        let (tx, rx) = oneshot::channel();
        self.shared
            .pending
            .insert(echo.clone(), Pending::Single(tx));
        if self
            .commands
            .send(Command::Send(action.to_json().to_string()))
            .is_err()
        {
            self.shared.pending.remove(&echo);
            return Err(Error::Connection("连接监督任务已退出".into()));
        }
        Ok((echo, rx))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn send_stream_request(
        &self,
        mut action: Action,
        tx: mpsc::Sender<Result<ApiResponse>>,
        overflow: Arc<AtomicBool>,
        max_buffer_bytes: usize,
    ) -> Result<String> {
        if !self.is_connected() {
            return Err(Error::NotConnected);
        }
        let echo = Uuid::new_v4().simple().to_string();
        action.echo = Some(echo.clone());
        let action_name = action.action.clone();
        self.shared.pending.insert(
            echo.clone(),
            Pending::Stream(StreamPending {
                action: action_name,
                tx,
                overflow,
                max_buffer_bytes,
            }),
        );
        if self
            .commands
            .send(Command::Send(action.to_json().to_string()))
            .is_err()
        {
            self.shared.pending.remove(&echo);
            return Err(Error::Connection("连接监督任务已退出".into()));
        }
        Ok(echo)
    }

    pub fn send_unawaited(&self, mut action: Action) -> Result<()> {
        if !self.is_connected() {
            return Err(Error::NotConnected);
        }
        action.echo = None;
        self.commands
            .send(Command::Send(action.to_json().to_string()))
            .map_err(|_| Error::Connection("连接监督任务已退出".into()))
    }
}

async fn supervisor_forward(
    config: Config,
    mut cmd_rx: mpsc::UnboundedReceiver<Command>,
    shared: Arc<Shared>,
) {
    let rc = config.connection.reconnect.clone();
    let mut attempt: u32 = 0;

    loop {
        if shared.cancel.is_cancelled() {
            break;
        }
        shared.set_state(LinkState::Connecting);

        let url = match config.connection.forward_url() {
            Ok(url) => url,
            Err(error) => {
                tracing::error!(%error, "非法连接地址");
                break;
            }
        };

        let connect_timeout = Duration::from_millis(config.connection.connect_timeout_ms);
        let connect_result = tokio::time::timeout(connect_timeout, connect_ws(&url, &config)).await;

        match connect_result {
            Ok(Ok(ws)) => {
                shared.set_state(LinkState::Connected);
                tracing::info!(url = %redact_url(&url), "WebSocket 已连接");
                let started = Instant::now();
                let reason = run_session(ws, &mut cmd_rx, &shared, &config).await;
                shared.set_state(LinkState::Disconnected);
                drain_commands(&mut cmd_rx);
                fail_pending(&shared.pending, "连接已断开");
                if shared.cancel.is_cancelled() {
                    break;
                }
                if started.elapsed() >= Duration::from_millis(rc.stable_after_ms) {
                    attempt = 0;
                }
                tracing::warn!(%reason, "WebSocket 会话结束");
            }
            Ok(Err(error)) => tracing::warn!(%error, "WebSocket 连接失败"),
            Err(_) => tracing::warn!("WebSocket 连接超时"),
        }

        if !rc.enabled {
            tracing::error!("未建立连接且重连已禁用，停止连接");
            break;
        }
        attempt += 1;
        if rc.max_attempts > 0 && attempt > rc.max_attempts {
            tracing::error!(max_attempts = rc.max_attempts, "已达最大重连次数，停止连接");
            break;
        }
        let delay = backoff_delay(rc.initial_delay_ms, rc.max_delay_ms, attempt);
        tracing::info!(delay_ms = delay.as_millis() as u64, attempt, "等待重连…");
        tokio::select! {
            _ = shared.cancel.cancelled() => break,
            _ = tokio::time::sleep(delay) => {}
        }
    }
    tracing::debug!("正向连接监督任务已退出");
}

async fn connect_ws(url: &url::Url, config: &Config) -> Result<WsStream> {
    let mut request = url
        .as_str()
        .into_client_request()
        .map_err(|e| Error::Config(format!("WebSocket URL 非法: {e}")))?;

    if let (TokenLocation::Bearer, Some(token)) =
        (config.connection.token_location, config.connection.token())
    {
        let value = HeaderValue::from_str(&format!("Bearer {token}"))
            .map_err(|_| Error::Config("访问令牌包含非法头字符".into()))?;
        request.headers_mut().insert("Authorization", value);
    }

    let ws_config = websocket_config(config);
    let (ws, _response) = connect_async_with_config(request, Some(ws_config), false)
        .await
        .map_err(|e| Error::Connection(e.to_string()))?;
    Ok(ws)
}

fn websocket_config(config: &Config) -> WebSocketConfig {
    let max = config.connection.max_message_bytes;
    WebSocketConfig::default()
        .max_message_size(Some(max))
        .max_frame_size(Some(max))
}

fn backoff_delay(initial_ms: u64, max_ms: u64, attempt: u32) -> Duration {
    let exponent = attempt.saturating_sub(1).min(30) as i32;
    let factor = 2_f64.powi(exponent);
    let ms = (initial_ms as f64 * factor).min(max_ms as f64) as u64;
    Duration::from_millis(ms.max(1))
}

fn redact_url(url: &url::Url) -> String {
    let mut clean = url.clone();
    clean.set_query(None);
    clean.to_string()
}

fn drain_commands(cmd_rx: &mut mpsc::UnboundedReceiver<Command>) {
    let mut dropped = 0usize;
    while let Ok(Command::Send(_)) = cmd_rx.try_recv() {
        dropped += 1;
    }
    if dropped > 0 {
        tracing::warn!(dropped, "断开期间有未发送的请求被丢弃");
    }
}

async fn supervisor_reverse(
    config: Config,
    mut cmd_rx: mpsc::UnboundedReceiver<Command>,
    mut sessions: mpsc::Receiver<WsStream>,
    shared: Arc<Shared>,
) {
    loop {
        let ws = tokio::select! {
            _ = shared.cancel.cancelled() => break,
            next = sessions.recv() => match next {
                Some(ws) => ws,
                None => break,
            },
        };
        shared.set_state(LinkState::Connected);
        let reason = run_session(ws, &mut cmd_rx, &shared, &config).await;
        shared.active.store(false, Ordering::SeqCst);
        shared.set_state(LinkState::Disconnected);
        drain_commands(&mut cmd_rx);
        fail_pending(&shared.pending, "连接已断开");
        if shared.cancel.is_cancelled() {
            break;
        }
        tracing::warn!(%reason, "反向 WebSocket 会话结束，继续监听");
    }
    tracing::debug!("反向连接监督任务已退出");
}

async fn accept_loop(
    listener: TcpListener,
    config: Config,
    session_tx: mpsc::Sender<WsStream>,
    shared: Arc<Shared>,
) {
    loop {
        let (stream, peer) = tokio::select! {
            _ = shared.cancel.cancelled() => break,
            accepted = listener.accept() => match accepted {
                Ok(pair) => pair,
                Err(error) => {
                    tracing::warn!(%error, "接受反向连接失败");
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                }
            },
        };

        let config = config.clone();
        let shared = shared.clone();
        let session_tx = session_tx.clone();
        tokio::spawn(async move {
            let handshake_timeout = Duration::from_millis(config.connection.connect_timeout_ms);
            let result = tokio::time::timeout(
                handshake_timeout,
                reverse_handshake(stream, &config, &shared),
            )
            .await;
            match result {
                Ok(Ok((ws, self_id))) => {
                    tracing::info!(self_id, %peer, "反向 WebSocket 已连接");
                    if session_tx.send(ws).await.is_err() {
                        shared.active.store(false, Ordering::SeqCst);
                    }
                }
                Ok(Err(error)) => tracing::warn!(%peer, %error, "反向握手被拒绝"),
                Err(_) => tracing::warn!(%peer, "反向握手超时"),
            }
        });
    }
}

fn reject(status: StatusCode, message: &str) -> ErrorResponse {
    let mut response =
        tokio_tungstenite::tungstenite::http::Response::new(Some(message.to_owned()));
    *response.status_mut() = status;
    response
}

fn constant_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    bool::from(a.ct_eq(b))
}

async fn reverse_handshake(
    stream: TcpStream,
    config: &Config,
    shared: &Arc<Shared>,
) -> Result<(WsStream, i64)> {
    let reverse = &config.connection.reverse;
    let expected_path = reverse.path.clone();
    let expected_token = config.connection.token().map(str::to_owned);
    let allowed_self_id = reverse.self_id;
    let shared_in_cb = shared.clone();
    let claimed = Arc::new(AtomicBool::new(false));
    let claimed_in_cb = claimed.clone();
    let self_id_slot = Arc::new(std::sync::Mutex::new(None::<i64>));
    let self_id_slot_cb = self_id_slot.clone();

    let ws_config = websocket_config(config);
    let result = accept_hdr_async_with_config(
        MaybeTlsStream::Plain(stream),
        move |request: &Request,
              response: Response|
              -> std::result::Result<Response, ErrorResponse> {
            if request.uri().path() != expected_path {
                return Err(reject(StatusCode::NOT_FOUND, "unknown WebSocket path"));
            }

            let self_id = request
                .headers()
                .get("x-self-id")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.trim().parse::<i64>().ok())
                .filter(|id| *id > 0);
            let Some(self_id) = self_id else {
                return Err(reject(
                    StatusCode::BAD_REQUEST,
                    "missing or invalid X-Self-ID",
                ));
            };
            if let Some(allowed) = allowed_self_id
                && allowed != self_id
            {
                return Err(reject(StatusCode::FORBIDDEN, "account is not allowed"));
            }

            let role = request
                .headers()
                .get("x-client-role")
                .and_then(|value| value.to_str().ok())
                .unwrap_or("");
            if !role.eq_ignore_ascii_case("universal") {
                return Err(reject(
                    StatusCode::BAD_REQUEST,
                    "only the Universal client role is supported on a single connection",
                ));
            }

            if let Some(token) = &expected_token {
                let header_token = request
                    .headers()
                    .get("authorization")
                    .and_then(|value| value.to_str().ok())
                    .and_then(|value| value.strip_prefix("Bearer "));
                let query_token = request.uri().query().and_then(|query| {
                    url::form_urlencoded::parse(query.as_bytes())
                        .find(|(key, _)| key == "access_token")
                        .map(|(_, value)| value.into_owned())
                });
                let authorized = header_token
                    .map(|presented| constant_eq(presented.as_bytes(), token.as_bytes()))
                    .unwrap_or(false)
                    || query_token
                        .map(|presented| constant_eq(presented.as_bytes(), token.as_bytes()))
                        .unwrap_or(false);
                if !authorized {
                    return Err(reject(StatusCode::UNAUTHORIZED, "invalid access token"));
                }
            }

            match shared_in_cb.active.compare_exchange(
                false,
                true,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    claimed_in_cb.store(true, Ordering::Release);
                    if let Ok(mut slot) = self_id_slot_cb.lock() {
                        *slot = Some(self_id);
                    }
                    Ok(response)
                }
                Err(_) => Err(reject(
                    StatusCode::CONFLICT,
                    "another reverse WebSocket session is already active",
                )),
            }
        },
        Some(ws_config),
    )
    .await;

    match result {
        Ok(ws) => {
            let self_id = self_id_slot.lock().ok().and_then(|slot| *slot).unwrap_or(0);
            Ok((ws, self_id))
        }
        Err(error) => {
            if claimed.load(Ordering::Acquire) {
                shared.active.store(false, Ordering::SeqCst);
            }
            Err(Error::Connection(format!("反向握手失败: {error}")))
        }
    }
}

async fn run_session(
    mut ws: WsStream,
    cmd_rx: &mut mpsc::UnboundedReceiver<Command>,
    shared: &Arc<Shared>,
    config: &Config,
) -> String {
    let write_timeout = Duration::from_millis(config.connection.write_timeout_ms);
    let idle_timeout = (config.connection.idle_timeout_ms > 0)
        .then(|| Duration::from_millis(config.connection.idle_timeout_ms));
    let mut ping_timer = (config.connection.heartbeat_interval_ms > 0).then(|| {
        let mut interval = tokio::time::interval(Duration::from_millis(
            config.connection.heartbeat_interval_ms,
        ));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        interval
    });
    let mut last_rx = Instant::now();

    loop {
        tokio::select! {
            _ = shared.cancel.cancelled() => {
                let _ = tokio::time::timeout(write_timeout, ws.close(None)).await;
                return "已请求关闭".into();
            }
            command = cmd_rx.recv() => match command {
                Some(Command::Send(text)) => {
                    match tokio::time::timeout(write_timeout, ws.send(WsMessage::Text(text.into()))).await {
                        Ok(Ok(())) => {}
                        Ok(Err(error)) => return format!("上行发送失败: {error}"),
                        Err(_) => return "上行发送超时".into(),
                    }
                }
                None => {
                    let _ = tokio::time::timeout(write_timeout, ws.close(None)).await;
                    return "发送通道关闭".into();
                }
            },
            _ = async {
                match ping_timer.as_mut() {
                    Some(timer) => { timer.tick().await; }
                    None => std::future::pending::<()>().await,
                }
            } => {
                if let Some(idle) = idle_timeout
                    && last_rx.elapsed() >= idle
                {
                    return format!("超过 {idle:?} 未收到数据");
                }
                match tokio::time::timeout(write_timeout, ws.send(WsMessage::Ping(Vec::new().into()))).await {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => return format!("心跳发送失败: {error}"),
                    Err(_) => return "心跳发送超时".into(),
                }
            }
            frame = ws.next() => match frame {
                Some(Ok(WsMessage::Text(text))) => {
                    last_rx = Instant::now();
                    route_frame(text.as_str(), shared);
                }
                Some(Ok(WsMessage::Binary(bytes))) => {
                    last_rx = Instant::now();
                    match String::from_utf8(bytes.to_vec()) {
                        Ok(text) => route_frame(&text, shared),
                        Err(_) => tracing::warn!("收到非 UTF-8 的二进制帧，已忽略"),
                    }
                }
                Some(Ok(WsMessage::Ping(payload))) => {
                    last_rx = Instant::now();
                    let _ = tokio::time::timeout(write_timeout, ws.send(WsMessage::Pong(payload))).await;
                }
                Some(Ok(WsMessage::Pong(_))) => {
                    last_rx = Instant::now();
                }
                Some(Ok(WsMessage::Close(frame))) => {
                    return format!("协议端关闭连接: {frame:?}");
                }
                Some(Ok(WsMessage::Frame(_))) => {}
                Some(Err(error)) => return format!("下行读取失败: {error}"),
                None => return "下行流结束".into(),
            }
        }
    }
}

fn route_frame(text: &str, shared: &Shared) {
    let value: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(error) => {
            tracing::warn!(error = %error, "下行帧 JSON 解析失败");
            return;
        }
    };

    if let Some(echo_value) = value.get("echo") {
        let Some(echo) = echo_value.as_str() else {
            tracing::debug!("收到无法关联的 echo 回执，已忽略");
            return;
        };
        let Some((_, entry)) = shared.pending.remove(echo) else {
            tracing::debug!(%echo, "收到无等待者的回执（可能已超时），已忽略");
            return;
        };
        match entry {
            Pending::Single(tx) => {
                let _ = tx.send(ApiResponse::parse(&value));
            }
            Pending::Stream(stream) => {
                deliver_stream_frame(text.len(), echo.to_string(), stream, &value, shared)
            }
        }
        return;
    }

    let frame = Arc::new(value);
    match shared.events.try_send(frame) {
        Ok(()) => {}
        Err(mpsc::error::TrySendError::Full(_)) => {
            let dropped = shared.dropped.fetch_add(1, Ordering::Relaxed) + 1;
            if dropped == 1 || dropped.is_multiple_of(100) {
                tracing::warn!(dropped, "事件处理队列已满，丢弃事件");
            }
        }
        Err(mpsc::error::TrySendError::Closed(_)) => {
            tracing::debug!("事件接收端已关闭");
        }
    }
}

fn deliver_stream_frame(
    frame_bytes: usize,
    echo: String,
    stream: StreamPending,
    value: &Value,
    shared: &Shared,
) {
    if frame_bytes > stream.max_buffer_bytes {
        stream.overflow.store(true, Ordering::Release);
        return;
    }

    let response = match ApiResponse::parse(value) {
        Ok(response) => response,
        Err(error) => {
            let _ = stream.tx.try_send(Err(error));
            return;
        }
    };

    let terminal = match stream_terminal(&stream.action, &response) {
        Ok(terminal) => terminal,
        Err(error) => {
            let _ = stream.tx.try_send(Err(error));
            return;
        }
    };

    match stream.tx.try_send(Ok(response)) {
        Ok(()) => {}
        Err(mpsc::error::TrySendError::Full(_)) => {
            stream.overflow.store(true, Ordering::Release);
            return;
        }
        Err(mpsc::error::TrySendError::Closed(_)) => return,
    }

    if !terminal {
        shared.pending.insert(echo, Pending::Stream(stream));
    }
}

fn stream_terminal(action: &str, response: &ApiResponse) -> Result<bool> {
    if !response.is_ok() {
        return Ok(true);
    }
    if action == "upload_file_stream" {
        return Ok(true);
    }
    let marked = response.extra.get("stream").and_then(Value::as_str) == Some("stream-action");
    if !marked {
        return Err(Error::InvalidResponse(
            "流式响应缺少 stream-action 标记".into(),
        ));
    }
    match response.data.get("type").and_then(Value::as_str) {
        Some("response") => Ok(true),
        Some("stream") => Ok(false),
        _ => Err(Error::InvalidResponse("流式响应帧缺少有效的 type".into())),
    }
}

fn fail_pending(pending: &PendingTable, reason: &str) {
    let keys: Vec<String> = pending.iter().map(|entry| entry.key().clone()).collect();
    for key in keys {
        if let Some((_, entry)) = pending.remove(&key) {
            match entry {
                Pending::Single(tx) => {
                    let _ = tx.send(Err(Error::Connection(reason.to_owned())));
                }
                Pending::Stream(stream) => {
                    let _ = stream
                        .tx
                        .try_send(Err(Error::Connection(reason.to_owned())));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared_with_events() -> (Shared, mpsc::Receiver<Arc<Value>>) {
        let (events_tx, events_rx) = mpsc::channel::<Arc<Value>>(16);
        let (state_tx, _) = watch::channel(LinkState::Disconnected);
        (
            Shared {
                pending: Arc::new(DashMap::new()),
                state: state_tx,
                events: events_tx,
                dropped: Arc::new(AtomicU64::new(0)),
                cancel: CancellationToken::new(),
                active: AtomicBool::new(false),
            },
            events_rx,
        )
    }

    #[test]
    fn backoff_grows_and_caps() {
        assert_eq!(backoff_delay(1000, 30000, 1), Duration::from_millis(1000));
        assert_eq!(backoff_delay(1000, 30000, 2), Duration::from_millis(2000));
        assert_eq!(backoff_delay(1000, 30000, 3), Duration::from_millis(4000));
        assert_eq!(backoff_delay(1000, 30000, 30), Duration::from_millis(30000));
    }

    #[test]
    fn echo_frames_resolve_single_and_events_go_to_channel() {
        let (shared, mut events) = shared_with_events();
        let (tx, mut rx) = oneshot::channel();
        shared.pending.insert("abc".into(), Pending::Single(tx));

        route_frame(
            r#"{"status":"ok","retcode":0,"data":{"x":1},"echo":"abc"}"#,
            &shared,
        );
        assert!(events.try_recv().is_err(), "回执不应进入事件通道");
        let response = rx.try_recv().unwrap().unwrap();
        assert_eq!(response.data["x"], 1);

        route_frame(
            r#"{"post_type":"message","message_type":"private"}"#,
            &shared,
        );
        let event = events.try_recv().expect("事件应进入事件通道");
        assert_eq!(event["message_type"], "private");
    }

    #[test]
    fn stream_frames_are_delivered_until_terminal() {
        let (shared, _events) = shared_with_events();
        let (tx, mut rx) = mpsc::channel(8);
        let overflow = Arc::new(AtomicBool::new(false));
        shared.pending.insert(
            "s1".into(),
            Pending::Stream(StreamPending {
                action: "download_file_stream".into(),
                tx,
                overflow: overflow.clone(),
                max_buffer_bytes: 4096,
            }),
        );

        route_frame(
            r#"{"status":"ok","retcode":0,"stream":"stream-action","data":{"type":"stream","data_type":"file_info"},"echo":"s1"}"#,
            &shared,
        );
        assert!(shared.pending.contains_key("s1"), "非终止帧后应保留等待槽");
        route_frame(
            r#"{"status":"ok","retcode":0,"stream":"stream-action","data":{"type":"response"},"echo":"s1"}"#,
            &shared,
        );
        assert!(!shared.pending.contains_key("s1"), "终止帧后应移除等待槽");

        let first = rx.try_recv().unwrap().unwrap();
        assert_eq!(first.data["type"], "stream");
        let last = rx.try_recv().unwrap().unwrap();
        assert_eq!(last.data["type"], "response");
        assert!(rx.try_recv().is_err(), "终止后不应再有帧");
        assert!(!overflow.load(Ordering::Relaxed));
    }

    #[test]
    fn failed_stream_envelope_is_terminal_even_without_marker() {
        let response =
            ApiResponse::parse(&serde_json::json!({"status": "failed", "retcode": 1200})).unwrap();
        assert!(stream_terminal("download_file_stream", &response).unwrap());
    }
}
