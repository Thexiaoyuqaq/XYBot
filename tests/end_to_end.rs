use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::{accept_async, connect_async};

use xybot::app::App;
use xybot::config::{Config, ConnectionMode, ReverseConfig};
use xybot::event::GroupMessageEvent;
use xybot::message::Message;
use xybot::onebot::action::Action;
use xybot::{Api, Error, Result};

async fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    listener.local_addr().unwrap().port()
}

fn forward_config(port: u16) -> Config {
    let mut config = Config::parse(xybot::config::DEFAULT_CONFIG).unwrap();
    config.connection.mode = ConnectionMode::Forward;
    config.connection.url = format!("ws://127.0.0.1:{port}/");
    config.connection.heartbeat_interval_ms = 0;
    config.connection.idle_timeout_ms = 0;
    config.connection.reconnect.enabled = false;
    let scratch = std::env::temp_dir().join(format!("xybot-e2e-{}", std::process::id()));
    config.plugins.directory = scratch.join("plugins").to_string_lossy().into_owned();
    config.plugins.config_root = scratch.join("config").to_string_lossy().into_owned();
    config.plugins.data_root = scratch.join("data").to_string_lossy().into_owned();
    config.api.timeout_ms = 2_000;
    config.events.handler_timeout_ms = 2_000;
    config.logging.event_log = false;
    config
}

fn group_event(message_id: i64, text: &str) -> Value {
    json!({
        "time": 1_700_000_000,
        "self_id": 10_001,
        "post_type": "message",
        "message_type": "group",
        "sub_type": "normal",
        "message_id": message_id,
        "group_id": 20_001,
        "user_id": 30_001,
        "message": [{"type": "text", "data": {"text": text}}],
        "raw_message": text,
        "font": 0,
        "sender": {"user_id": 30_001, "nickname": "tester", "card": "", "role": "member"}
    })
}

#[tokio::test]
async fn forward_event_triggers_typed_handler_and_reply_roundtrip() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();

    let server = tokio::spawn(async move {
        let (stream, _peer) = listener.accept().await.unwrap();
        let mut ws = accept_async(stream).await.unwrap();

        ws.send(WsMessage::Text(group_event(42, "ping").to_string().into()))
            .await
            .unwrap();

        let frame = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("等待回复动作超时")
            .unwrap()
            .unwrap();
        let WsMessage::Text(text) = frame else {
            panic!("期望文本帧")
        };
        let request: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(request["action"], "send_group_msg");
        assert_eq!(request["params"]["group_id"], 20_001);
        let message_text = request["params"]["message"]
            .as_array()
            .expect("段数组格式")
            .iter()
            .filter_map(|seg| seg["data"]["text"].as_str())
            .collect::<String>();
        assert_eq!(message_text, "pong");
        let echo = request["echo"].as_str().expect("echo 应存在").to_owned();

        ws.send(WsMessage::Text(
            json!({"status": "ok", "retcode": 0, "data": {"message_id": 777}, "echo": echo})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();

        let _ = ws.next().await;
    });

    let (done_tx, mut done_rx) = mpsc::unbounded_channel::<i64>();
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();

    let app = App::builder()
        .config(forward_config(port))
        .on::<GroupMessageEvent, _, _>(move |ctx, event| {
            let done_tx = done_tx.clone();
            async move {
                assert_eq!(event.text(), "ping");
                assert_eq!(event.group_id, 20_001);
                let message_id = ctx.reply(Message::from_text("pong")).await?;
                let _ = done_tx.send(message_id);
                Ok(())
            }
        })
        .run_until(async move {
            let _ = shutdown_rx.await;
        });

    let app_task = tokio::spawn(app);
    let message_id = tokio::time::timeout(Duration::from_secs(5), done_rx.recv())
        .await
        .expect("处理器未在超时内完成")
        .expect("处理器通道关闭");
    assert_eq!(message_id, 777);

    let _ = shutdown_tx.send(());
    tokio::time::timeout(Duration::from_secs(5), app_task)
        .await
        .expect("App 未在超时内关停")
        .unwrap()
        .unwrap();

    let _ = server.await;
}

#[tokio::test]
async fn reverse_handshake_validates_headers_and_reuses_connection() {
    let port = free_port().await;
    let mut config = forward_config(port);
    config.connection.mode = ConnectionMode::Reverse;
    config.connection.access_token = Some("secret".into());
    config.connection.reverse = ReverseConfig {
        bind: SocketAddr::from(([127, 0, 0, 1], port)),
        path: "/onebot/v11/ws".into(),
        self_id: Some(10_001),
    };

    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let app = App::builder()
        .config(config)
        .on::<GroupMessageEvent, _, _>(|ctx, _event| async move {
            ctx.reply(Message::from_text("反向回复")).await?;
            Ok(())
        })
        .run_until(async move {
            let _ = shutdown_rx.await;
        });
    let app_task = tokio::spawn(app);

    let url = format!("ws://127.0.0.1:{port}/onebot/v11/ws?access_token=secret");
    let mut connected = None;
    for _ in 0..50 {
        let mut request = url.as_str().into_client_request().unwrap();
        request
            .headers_mut()
            .insert("X-Self-ID", HeaderValue::from_static("10001"));
        request
            .headers_mut()
            .insert("X-Client-Role", HeaderValue::from_static("Universal"));
        if let Ok(pair) = connect_async(request).await {
            connected = Some(pair.0);
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let mut ws = connected.expect("反向 WebSocket 应能连接");

    {
        let mut request = url.as_str().into_client_request().unwrap();
        request
            .headers_mut()
            .insert("X-Self-ID", HeaderValue::from_static("10001"));
        request
            .headers_mut()
            .insert("X-Client-Role", HeaderValue::from_static("Universal"));
        let error = connect_async(request).await.expect_err("重复会话应失败");
        match error {
            tokio_tungstenite::tungstenite::Error::Http(response) => {
                assert_eq!(response.status().as_u16(), 409);
            }
            other => panic!("期望 HTTP 409，实际: {other}"),
        }
    }

    {
        let mut request = request_without_secret(port);
        request
            .headers_mut()
            .insert("X-Self-ID", HeaderValue::from_static("10001"));
        let error = connect_async(request).await.expect_err("缺少角色头应失败");
        match error {
            tokio_tungstenite::tungstenite::Error::Http(response) => {
                assert!(matches!(response.status().as_u16(), 400 | 401));
            }
            other => panic!("期望握手拒绝，实际: {other}"),
        }
    }

    {
        let mut request = format!("ws://127.0.0.1:{port}/onebot/v11/ws?access_token=wrong")
            .as_str()
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("X-Self-ID", HeaderValue::from_static("10001"));
        request
            .headers_mut()
            .insert("X-Client-Role", HeaderValue::from_static("Universal"));
        let error = connect_async(request).await.expect_err("错误令牌应失败");
        match error {
            tokio_tungstenite::tungstenite::Error::Http(response) => {
                assert_eq!(response.status().as_u16(), 401);
            }
            other => panic!("期望 HTTP 401，实际: {other}"),
        }
    }

    ws.send(WsMessage::Text(group_event(9, "hi").to_string().into()))
        .await
        .unwrap();
    let frame = tokio::time::timeout(Duration::from_secs(5), ws.next())
        .await
        .expect("等待反向回复超时")
        .unwrap()
        .unwrap();
    let WsMessage::Text(text) = frame else {
        panic!("期望文本帧")
    };
    let request: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(request["action"], "send_group_msg");
    assert_eq!(request["params"]["group_id"], 20_001);
    let echo = request["echo"].as_str().unwrap().to_owned();
    ws.send(WsMessage::Text(
        json!({"status": "ok", "retcode": 0, "data": {"message_id": 888}, "echo": echo})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();

    let _ = shutdown_tx.send(());
    tokio::time::timeout(Duration::from_secs(5), app_task)
        .await
        .expect("App 未在超时内关停")
        .unwrap()
        .unwrap();
}

fn request_without_secret(port: u16) -> tokio_tungstenite::tungstenite::http::Request<()> {
    format!("ws://127.0.0.1:{port}/onebot/v11/ws")
        .as_str()
        .into_client_request()
        .unwrap()
}

#[tokio::test]
async fn api_call_times_out_and_reports_not_connected() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let mut config = forward_config(port);
    config.connection.reconnect.enabled = true;
    config.api.timeout_ms = 150;
    let (api, _events_rx): (Api, _) = Api::bind(config).await.unwrap();
    let action = Action::custom("get_status", json!({}));
    let error = api.call(action).await.unwrap_err();
    assert!(
        matches!(error, Error::NotConnected | Error::ApiTimeout(_)),
        "实际: {error}"
    );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = accept_async(stream).await.unwrap();

        let _ = ws.next().await;
        tokio::time::sleep(Duration::from_millis(400)).await;
    });

    let mut config = forward_config(port);
    config.api.timeout_ms = 150;
    let (api, _events_rx) = Api::bind(config).await.unwrap();
    for _ in 0..50 {
        if api.transport().is_connected() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let error = api
        .call(Action::custom("get_status", json!({})))
        .await
        .unwrap_err();
    assert!(matches!(error, Error::ApiTimeout(_)), "实际: {error}");
    let _ = server.await;
}

#[tokio::test]
async fn streamed_frames_are_collected_until_terminal_response() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = accept_async(stream).await.unwrap();
        let frame = ws.next().await.unwrap().unwrap();
        let WsMessage::Text(text) = frame else {
            panic!()
        };
        let request: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(request["action"], "download_file_stream");
        let echo = request["echo"].as_str().unwrap().to_owned();
        for (data_type, payload_type) in [("file_info", "stream"), ("file_complete", "response")] {
            ws.send(WsMessage::Text(
                json!({
                    "status": "ok",
                    "retcode": 0,
                    "stream": "stream-action",
                    "data": {"type": payload_type, "data_type": data_type},
                    "echo": echo
                })
                .to_string()
                .into(),
            ))
            .await
            .unwrap();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    });

    let config = forward_config(port);
    let (api, _events_rx) = Api::bind(config).await.unwrap();
    for _ in 0..50 {
        if api.transport().is_connected() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let mut stream = api
        .request_stream(
            Action::custom("download_file_stream", json!({"file": "x"})),
            Default::default(),
        )
        .await
        .unwrap();
    let first = stream.next().await.unwrap().unwrap();
    assert_eq!(first.data["data_type"], "file_info");
    let last = stream.next().await.unwrap().unwrap();
    assert_eq!(last.data["data_type"], "file_complete");
    assert!(stream.next().await.is_none(), "终止帧之后流应结束");
    let _ = server.await;
}

#[allow(dead_code)]
fn _unused(_: Arc<()>, _: Result<()>) {}
