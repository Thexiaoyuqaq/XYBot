use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::sync::{Semaphore, mpsc};

use crate::config::Config;
use crate::error::{Error, Result};
use crate::onebot::action::{Action, ApiAction};
use crate::onebot::response::ApiResponse;
use crate::transport::{PendingTable, Transport};

pub const DEFAULT_MAX_BUFFER_BYTES: usize = 32 * 1024 * 1024;

pub const DEFAULT_MAX_BUFFERED_FRAMES: usize = 256;

#[derive(Debug, Clone)]
pub struct StreamOptions {
    pub max_buffer_bytes: usize,

    pub max_buffered_frames: usize,

    pub timeout_ms: Option<u64>,
}

impl Default for StreamOptions {
    fn default() -> Self {
        Self {
            max_buffer_bytes: DEFAULT_MAX_BUFFER_BYTES,
            max_buffered_frames: DEFAULT_MAX_BUFFERED_FRAMES,
            timeout_ms: None,
        }
    }
}

#[derive(Clone)]
pub struct Api {
    transport: Transport,
    timeout: Duration,
    semaphore: Arc<Semaphore>,
}

impl Api {
    pub async fn bind(config: Config) -> Result<(Self, mpsc::Receiver<Arc<Value>>)> {
        let (events_tx, events_rx) = mpsc::channel(config.events.queue_capacity.max(1));
        let transport = Transport::start(config.clone(), events_tx).await?;
        let api = Self {
            transport,
            timeout: config.api_timeout(),
            semaphore: Arc::new(Semaphore::new(config.api.max_concurrent.max(1))),
        };
        Ok((api, events_rx))
    }

    pub fn transport(&self) -> &Transport {
        &self.transport
    }

    pub async fn call_response(&self, action: Action) -> Result<ApiResponse> {
        let _permit = self
            .semaphore
            .acquire()
            .await
            .map_err(|_| Error::other("API 并发闸门已关闭"))?;
        let (echo, rx) = self.transport.send_request(action)?;
        match tokio::time::timeout(self.timeout, rx).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(Error::Connection("响应通道已关闭".into())),
            Err(_) => {
                self.transport.forget(&echo);
                Err(Error::ApiTimeout(echo))
            }
        }
    }

    pub async fn call(&self, action: Action) -> Result<Value> {
        self.call_response(action).await?.into_data()
    }

    pub async fn call_as<T: DeserializeOwned>(&self, action: Action) -> Result<T> {
        self.call_response(action).await?.data_as()
    }

    pub async fn execute<A: ApiAction>(&self, action: A) -> Result<A::Output> {
        let response = self.call_response(action.to_action()?).await?;
        A::decode(response)
    }

    pub fn call_async(&self, action: Action) -> Result<()> {
        self.transport.send_unawaited(action)
    }

    pub async fn request_stream(
        &self,
        action: Action,
        options: StreamOptions,
    ) -> Result<ResponseStream> {
        if options.max_buffer_bytes == 0 {
            return Err(Error::other("max_buffer_bytes 必须为正整数"));
        }
        let (tx, rx) = mpsc::channel::<Result<ApiResponse>>(options.max_buffered_frames.max(1));
        let overflow = Arc::new(AtomicBool::new(false));
        let echo = self.transport.send_stream_request(
            action,
            tx,
            overflow.clone(),
            options.max_buffer_bytes,
        )?;

        let deadline = match options.timeout_ms {
            Some(0) => None,
            Some(ms) => Some(Instant::now() + Duration::from_millis(ms)),
            None => Some(Instant::now() + self.timeout),
        };

        Ok(ResponseStream {
            rx,
            echo,
            pending: self.transport.pending_table(),
            overflow,
            deadline,
            finished: false,
        })
    }
}

pub struct ResponseStream {
    rx: mpsc::Receiver<Result<ApiResponse>>,
    echo: String,
    pending: PendingTable,
    overflow: Arc<AtomicBool>,
    deadline: Option<Instant>,
    finished: bool,
}

impl ResponseStream {
    pub async fn next(&mut self) -> Option<Result<ApiResponse>> {
        if self.finished {
            return None;
        }
        let received = match self.deadline {
            Some(deadline) => {
                match tokio::time::timeout_at(deadline.into(), self.rx.recv()).await {
                    Ok(received) => received,
                    Err(_) => {
                        self.pending.remove(&self.echo);
                        self.finished = true;
                        return Some(Err(Error::ApiTimeout(std::mem::take(&mut self.echo))));
                    }
                }
            }
            None => self.rx.recv().await,
        };
        match received {
            Some(item) => Some(item),
            None => {
                self.finished = true;
                self.pending.remove(&self.echo);
                if self.overflow.load(Ordering::Acquire) {
                    Some(Err(Error::StreamOverflow))
                } else {
                    None
                }
            }
        }
    }

    pub fn echo(&self) -> &str {
        &self.echo
    }
}

impl Drop for ResponseStream {
    fn drop(&mut self) {
        if !self.finished {
            self.pending.remove(&self.echo);
            self.finished = true;
        }
    }
}
