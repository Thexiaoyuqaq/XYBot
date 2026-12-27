mod log;
pub mod types;

pub use types::{
    BotOfflineEvent, BotStatusEvent, BotStatusSubType, EssenceEvent, Event, EventEnvelope,
    EventKind, EventPayload, FriendAddEvent, FriendRequestEvent, GroupAdminChangeEvent,
    GroupBanEvent, GroupCardEvent, GroupHonorEvent, GroupIdentityStatus, GroupMemberChangeEvent,
    GroupMessageEvent, GroupMessageSentEvent, GroupRequestEvent, GroupRequestType, GroupTitleEvent,
    GroupUploadEvent, HeartbeatEvent, LifecycleEvent, LuckyKingEvent, MemberChange,
    MessageRecallEvent, OfflineFileEvent, OfflineFileInfo, OtherEvent, PokeEvent,
    PrivateMessageEvent, PrivateMessageSentEvent, RecallScope,
};

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::task::{Context as TaskContext, Poll};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::Value;
use tokio::sync::{Semaphore, mpsc, oneshot};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::bot::{Bot, Target};
use crate::config::EventsConfig;
use crate::error::{Error, Result};
use crate::message::Message;

#[derive(Clone)]
pub struct EventContext {
    bot: Bot,
    envelope: Arc<EventEnvelope>,
    stopped: Arc<AtomicBool>,
}

impl EventContext {
    pub(crate) fn new(bot: Bot, envelope: Arc<EventEnvelope>) -> Self {
        Self {
            bot,
            envelope,
            stopped: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn bot(&self) -> &Bot {
        &self.bot
    }

    pub fn envelope(&self) -> &Arc<EventEnvelope> {
        &self.envelope
    }

    pub fn event(&self) -> &Event {
        &self.envelope.event
    }

    pub fn raw(&self) -> &Value {
        &self.envelope.raw
    }

    pub fn stop_propagation(&self) {
        self.stopped.store(true, Ordering::Release);
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    fn message_route(&self) -> Option<(Target, i64)> {
        match self.event() {
            Event::GroupMessage(message) => {
                Some((Target::Group(message.group_id), message.message_id))
            }
            Event::PrivateMessage(message) => {
                Some((Target::Private(message.user_id), message.message_id))
            }
            _ => None,
        }
    }

    pub async fn reply(&self, message: impl Into<Message>) -> Result<i64> {
        let Some((target, _)) = self.message_route() else {
            return Err(Error::NotMessage("reply"));
        };
        self.bot.send_to(target, message).await
    }

    pub async fn quote(&self, message: impl Into<Message>) -> Result<i64> {
        let Some((target, message_id)) = self.message_route() else {
            return Err(Error::NotMessage("quote"));
        };
        let quoted = message.into().quoted(message_id)?;
        self.bot.send_to(target, quoted).await
    }

    pub async fn approve(&self) -> Result<()> {
        match self.event() {
            Event::FriendRequest(request) => {
                self.bot
                    .accept_friend_request(request.flag.clone(), None)
                    .await
            }
            Event::GroupRequest(request) => {
                let is_invite = matches!(request.sub_type, GroupRequestType::Invite);
                self.bot
                    .accept_group_request(request.flag.clone(), is_invite)
                    .await
            }
            _ => Err(Error::NotRequest("approve")),
        }
    }

    pub async fn reject(&self) -> Result<()> {
        self.reject_with_reason(None::<String>).await
    }

    pub async fn reject_with_reason(&self, reason: impl Into<Option<String>>) -> Result<()> {
        let reason = reason.into();
        match self.event() {
            Event::FriendRequest(request) => {
                self.bot.reject_friend_request(request.flag.clone()).await
            }
            Event::GroupRequest(request) => {
                self.bot
                    .reject_group_request(request.flag.clone(), reason)
                    .await
            }
            _ => Err(Error::NotRequest("reject")),
        }
    }

    pub async fn quick_operation(&self, operation: serde_json::Map<String, Value>) -> Result<()> {
        let Some(context) = self.raw().as_object().cloned() else {
            return Err(Error::other("当前事件原始帧不是 JSON 对象"));
        };
        self.bot.handle_quick_operation(context, operation).await
    }
}

#[derive(Debug, Clone)]
pub struct CommandOptions {
    pub prefixes: Vec<String>,

    pub trim: bool,

    pub case_sensitive: bool,
}

impl Default for CommandOptions {
    fn default() -> Self {
        Self {
            prefixes: vec!["/".into()],
            trim: true,
            case_sensitive: false,
        }
    }
}

impl CommandOptions {
    pub fn no_prefix() -> Self {
        Self {
            prefixes: vec![String::new()],
            ..Self::default()
        }
    }

    pub fn with_prefix(prefix: impl Into<String>) -> Self {
        Self {
            prefixes: vec![prefix.into()],
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandMatch {
    pub command: String,

    pub text: String,

    pub args: Vec<String>,

    pub rest: String,

    pub prefix: String,
}

pub fn match_command(raw: &str, command: &str, options: &CommandOptions) -> Option<CommandMatch> {
    let raw = if options.trim { raw.trim() } else { raw };
    for prefix in &options.prefixes {
        if !prefix.is_empty() && !raw.starts_with(prefix.as_str()) {
            continue;
        }
        let text = if prefix.is_empty() {
            raw
        } else {
            raw[prefix.len()..].trim_start()
        };
        if text.is_empty() {
            continue;
        }
        let Some(head) = text.split_whitespace().next() else {
            continue;
        };
        let matches = if options.case_sensitive {
            head == command
        } else {
            head.to_lowercase() == command.to_lowercase()
        };
        if !matches {
            continue;
        }
        let rest = text[head.len()..].trim().to_owned();
        let args = if rest.is_empty() {
            Vec::new()
        } else {
            rest.split_whitespace().map(str::to_owned).collect()
        };
        return Some(CommandMatch {
            command: head.to_owned(),
            text: text.to_owned(),
            args,
            rest,
            prefix: prefix.clone(),
        });
    }
    None
}

type BoxResultFuture = BoxFuture<'static, Result<()>>;
type HandlerFn = Arc<dyn Fn(EventContext, Arc<EventEnvelope>) -> BoxResultFuture + Send + Sync>;
type TypedHandlerFn =
    Arc<dyn Fn(EventContext, Arc<EventEnvelope>) -> Option<BoxResultFuture> + Send + Sync>;
type MiddlewareFn = Arc<
    dyn Fn(EventContext, Arc<EventEnvelope>) -> BoxFuture<'static, Result<MiddlewareControl>>
        + Send
        + Sync,
>;
type CommandHandlerFn = Arc<dyn Fn(EventContext, CommandMatch) -> BoxResultFuture + Send + Sync>;
type Predicate = Arc<dyn Fn(&EventEnvelope) -> bool + Send + Sync>;

pub enum MiddlewareControl {
    Continue,

    Stop,
}

struct CommandEntry {
    command: String,
    options: CommandOptions,
    handler: CommandHandlerFn,
}

struct Waiter {
    id: u64,
    predicate: Predicate,
    tx: oneshot::Sender<Arc<EventEnvelope>>,
}

struct BusInner {
    typed: RwLock<Vec<TypedHandlerFn>>,
    by_kind: RwLock<std::collections::HashMap<EventKind, Vec<HandlerFn>>>,
    any: RwLock<Vec<HandlerFn>>,
    middleware: RwLock<Vec<MiddlewareFn>>,
    commands: RwLock<Vec<CommandEntry>>,
    waiters: Mutex<Vec<Waiter>>,
    next_waiter: AtomicU64,
}

#[derive(Clone)]
pub struct EventBus {
    inner: Arc<BusInner>,
    bot: Bot,
    handler_timeout: Duration,
}

impl EventBus {
    pub fn new(bot: Bot) -> Self {
        Self {
            inner: Arc::new(BusInner {
                typed: RwLock::new(Vec::new()),
                by_kind: RwLock::new(std::collections::HashMap::new()),
                any: RwLock::new(Vec::new()),
                middleware: RwLock::new(Vec::new()),
                commands: RwLock::new(Vec::new()),
                waiters: Mutex::new(Vec::new()),
                next_waiter: AtomicU64::new(1),
            }),
            bot,
            handler_timeout: Duration::from_secs(30),
        }
    }

    pub fn with_handler_timeout(mut self, timeout: Duration) -> Self {
        self.handler_timeout = timeout;
        self
    }

    pub fn bot(&self) -> &Bot {
        &self.bot
    }

    pub fn on<P, F, Fut>(&self, handler: F)
    where
        P: EventPayload,
        F: Fn(EventContext, Arc<P>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        let invoke: TypedHandlerFn = Arc::new(move |ctx, envelope| {
            let payload = P::select(&envelope.event)?;
            Some(Box::pin(handler(ctx, payload)))
        });
        self.inner
            .typed
            .write()
            .expect("bus lock poisoned")
            .push(invoke);
    }

    pub fn on_kind<F, Fut>(&self, kind: EventKind, handler: F)
    where
        F: Fn(EventContext, Arc<EventEnvelope>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        let invoke: HandlerFn = Arc::new(move |ctx, envelope| Box::pin(handler(ctx, envelope)));
        self.inner
            .by_kind
            .write()
            .expect("bus lock poisoned")
            .entry(kind)
            .or_default()
            .push(invoke);
    }

    pub fn on_any<F, Fut>(&self, handler: F)
    where
        F: Fn(EventContext, Arc<EventEnvelope>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        let invoke: HandlerFn = Arc::new(move |ctx, envelope| Box::pin(handler(ctx, envelope)));
        self.inner
            .any
            .write()
            .expect("bus lock poisoned")
            .push(invoke);
    }

    pub fn use_middleware<F, Fut>(&self, middleware: F)
    where
        F: Fn(EventContext, Arc<EventEnvelope>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<MiddlewareControl>> + Send + 'static,
    {
        let invoke: MiddlewareFn =
            Arc::new(move |ctx, envelope| Box::pin(middleware(ctx, envelope)));
        self.inner
            .middleware
            .write()
            .expect("bus lock poisoned")
            .push(invoke);
    }

    pub fn command<F, Fut>(&self, command: &str, handler: F)
    where
        F: Fn(EventContext, CommandMatch) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        self.command_with(command, CommandOptions::default(), handler);
    }

    pub fn command_with<F, Fut>(&self, command: &str, options: CommandOptions, handler: F)
    where
        F: Fn(EventContext, CommandMatch) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        let entry = CommandEntry {
            command: command.to_owned(),
            options,
            handler: Arc::new(move |ctx, matched| Box::pin(handler(ctx, matched))),
        };
        self.inner
            .commands
            .write()
            .expect("bus lock poisoned")
            .push(entry);
    }

    pub fn wait_for<F>(&self, predicate: F) -> EventWaiter
    where
        F: Fn(&EventEnvelope) -> bool + Send + Sync + 'static,
    {
        let id = self.inner.next_waiter.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.inner
            .waiters
            .lock()
            .expect("waiter lock poisoned")
            .push(Waiter {
                id,
                predicate: Arc::new(predicate),
                tx,
            });
        EventWaiter {
            bus: self.clone(),
            id,
            rx: Some(rx),
        }
    }

    fn take_matching_waiters(
        &self,
        envelope: &EventEnvelope,
    ) -> Vec<oneshot::Sender<Arc<EventEnvelope>>> {
        let mut waiters = self.inner.waiters.lock().expect("waiter lock poisoned");
        let mut senders = Vec::new();
        let mut index = 0;
        while index < waiters.len() {
            if (waiters[index].predicate)(envelope) {
                senders.push(waiters.remove(index).tx);
            } else {
                index += 1;
            }
        }
        senders
    }

    fn cancel_waiter(&self, id: u64) {
        let mut waiters = self.inner.waiters.lock().expect("waiter lock poisoned");
        if let Some(index) = waiters.iter().position(|waiter| waiter.id == id) {
            waiters.remove(index);
        }
    }

    pub async fn dispatch(&self, envelope: Arc<EventEnvelope>) {
        let ctx = EventContext::new(self.bot.clone(), envelope.clone());

        let middleware: Vec<MiddlewareFn> = {
            let guard = self.inner.middleware.read().expect("bus lock poisoned");
            guard.clone()
        };
        for layer in middleware {
            if ctx.is_stopped() {
                return;
            }
            match layer(ctx.clone(), envelope.clone()).await {
                Ok(MiddlewareControl::Continue) => {}
                Ok(MiddlewareControl::Stop) => return,
                Err(error) => {
                    tracing::error!(%error, "事件中间件执行失败，已终止本次分发");
                    return;
                }
            }
        }
        if ctx.is_stopped() {
            return;
        }

        for waiter in self.take_matching_waiters(&envelope) {
            let _ = waiter.send(envelope.clone());
        }

        let typed: Vec<TypedHandlerFn> = {
            let guard = self.inner.typed.read().expect("bus lock poisoned");
            guard.clone()
        };
        for invoke in typed {
            if ctx.is_stopped() {
                return;
            }
            if let Some(future) = invoke(ctx.clone(), envelope.clone()) {
                self.run_handler("typed", future).await;
            }
        }

        let kind = envelope.event.kind();
        let kind_handlers: Vec<HandlerFn> = {
            let guard = self.inner.by_kind.read().expect("bus lock poisoned");
            guard.get(&kind).cloned().unwrap_or_default()
        };
        for handler in kind_handlers {
            if ctx.is_stopped() {
                return;
            }
            self.run_handler("kind", handler(ctx.clone(), envelope.clone()))
                .await;
        }

        let any: Vec<HandlerFn> = {
            let guard = self.inner.any.read().expect("bus lock poisoned");
            guard.clone()
        };
        for handler in any {
            if ctx.is_stopped() {
                return;
            }
            self.run_handler("any", handler(ctx.clone(), envelope.clone()))
                .await;
        }

        if let Some(raw_message) = message_raw_message(&envelope.event) {
            let commands: Vec<(String, CommandOptions, CommandHandlerFn)> = {
                let guard = self.inner.commands.read().expect("bus lock poisoned");
                guard
                    .iter()
                    .map(|entry| {
                        (
                            entry.command.clone(),
                            entry.options.clone(),
                            entry.handler.clone(),
                        )
                    })
                    .collect()
            };
            for (command, options, handler) in commands {
                if ctx.is_stopped() {
                    return;
                }
                if let Some(matched) = match_command(raw_message, &command, &options) {
                    self.run_handler("command", handler(ctx.clone(), matched))
                        .await;
                }
            }
        }
    }

    async fn run_handler<F: Future<Output = Result<()>>>(&self, label: &'static str, future: F) {
        match tokio::time::timeout(self.handler_timeout, future).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::error!(label, %error, "事件处理器失败"),
            Err(_) => tracing::error!(
                label,
                timeout_ms = self.handler_timeout.as_millis() as u64,
                "事件处理器超时"
            ),
        }
    }

    pub fn handler_count(&self) -> usize {
        let typed = self.inner.typed.read().expect("bus lock poisoned").len();
        let by_kind: usize = self
            .inner
            .by_kind
            .read()
            .expect("bus lock poisoned")
            .values()
            .map(Vec::len)
            .sum();
        let any = self.inner.any.read().expect("bus lock poisoned").len();
        let commands = self.inner.commands.read().expect("bus lock poisoned").len();
        typed + by_kind + any + commands
    }
}

fn message_raw_message(event: &Event) -> Option<&str> {
    match event {
        Event::PrivateMessage(message) => Some(&message.raw_message),
        Event::GroupMessage(message) => Some(&message.raw_message),
        Event::PrivateMessageSent(message) => Some(&message.raw_message),
        Event::GroupMessageSent(message) => Some(&message.raw_message),
        _ => None,
    }
}

#[derive(Default)]
struct NameCaches {
    groups: std::collections::HashMap<i64, Option<String>>,
    users: std::collections::HashMap<i64, Option<String>>,
    bot: Option<Option<String>>,
}

async fn resolve_group_name(
    bus: &EventBus,
    group_names: &mut std::collections::HashMap<i64, Option<String>>,
    envelope: &EventEnvelope,
    group_id: i64,
) -> Option<String> {
    if let Some(name) = envelope
        .raw
        .get("group_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        return Some(name.to_owned());
    }
    if let Some(cached) = group_names.get(&group_id) {
        return cached.clone();
    }
    let name = tokio::time::timeout(
        Duration::from_secs(2),
        bus.bot().get_group_info(group_id, false),
    )
    .await
    .ok()
    .and_then(|result| result.ok())
    .map(|info| info.group_name.trim().to_owned())
    .filter(|name| !name.is_empty());
    group_names.insert(group_id, name.clone());
    name
}

async fn resolve_names(
    bus: &EventBus,
    caches: &mut NameCaches,
    envelope: &EventEnvelope,
) -> log::EventNames {
    let mut names = log::EventNames::default();
    if let Some(group_id) = log::group_id(envelope) {
        names.group_name = resolve_group_name(bus, &mut caches.groups, envelope, group_id).await;
    }
    for user_id in log::user_ids(envelope) {
        let name = if let Some(cached) = caches.users.get(&user_id) {
            cached.clone()
        } else {
            let resolved = tokio::time::timeout(
                Duration::from_secs(2),
                bus.bot().get_stranger_info(user_id, false),
            )
            .await
            .ok()
            .and_then(|result| result.ok())
            .map(|info| info.nickname.trim().to_owned())
            .filter(|name| !name.is_empty());
            caches.users.insert(user_id, resolved.clone());
            resolved
        };
        names.users.insert(user_id, name);
    }
    if log::needs_bot_name(envelope) {
        if let Some(cached) = &caches.bot {
            names.bot_name = cached.clone();
        } else {
            let resolved = tokio::time::timeout(Duration::from_secs(2), bus.bot().get_login_info())
                .await
                .ok()
                .and_then(|result| result.ok())
                .map(|info| info.nickname.trim().to_owned())
                .filter(|name| !name.is_empty());
            caches.bot = Some(resolved.clone());
            names.bot_name = resolved;
        }
    }
    names
}

pub struct EventWaiter {
    bus: EventBus,
    id: u64,
    rx: Option<oneshot::Receiver<Arc<EventEnvelope>>>,
}

impl EventWaiter {
    pub async fn wait_timeout(self, timeout: Duration) -> Result<Arc<EventEnvelope>> {
        match tokio::time::timeout(timeout, self).await {
            Ok(result) => result,
            Err(_) => Err(Error::EventTimeout),
        }
    }
}

impl Future for EventWaiter {
    type Output = Result<Arc<EventEnvelope>>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<Self::Output> {
        let Some(rx) = self.rx.as_mut() else {
            return Poll::Ready(Err(Error::other("事件等待已结束")));
        };
        match Pin::new(rx).poll(cx) {
            Poll::Ready(Ok(envelope)) => {
                self.rx = None;
                Poll::Ready(Ok(envelope))
            }
            Poll::Ready(Err(_)) => {
                self.rx = None;
                Poll::Ready(Err(Error::other("事件等待已取消")))
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

impl Drop for EventWaiter {
    fn drop(&mut self) {
        if self.rx.is_some() {
            self.bus.cancel_waiter(self.id);
        }
    }
}

#[derive(Clone)]
pub struct EventPump {
    tracker: TaskTracker,
    cancel: CancellationToken,
}

impl EventPump {
    pub fn spawn(rx: mpsc::Receiver<Arc<Value>>, bus: EventBus, options: &EventsConfig) -> Self {
        Self::spawn_with_event_log(rx, bus, options, false)
    }

    pub fn spawn_with_event_log(
        mut rx: mpsc::Receiver<Arc<Value>>,
        bus: EventBus,
        options: &EventsConfig,
        event_log: bool,
    ) -> Self {
        let tracker = TaskTracker::new();
        let tracker_for_loop = tracker.clone();
        let cancel = CancellationToken::new();
        let cancel_for_loop = cancel.clone();
        let semaphore = Arc::new(Semaphore::new(options.max_concurrent.max(1)));
        let include_heartbeats = options.heartbeats;

        tokio::spawn(async move {
            let mut caches = NameCaches::default();
            loop {
                let raw = tokio::select! {
                    _ = cancel_for_loop.cancelled() => break,
                    raw = rx.recv() => match raw {
                        Some(raw) => raw,
                        None => break,
                    },
                };
                let envelope = match EventEnvelope::from_value((*raw).clone()) {
                    Ok(envelope) => Arc::new(envelope),
                    Err(error) => {
                        tracing::warn!(%error, "事件解析失败，已忽略");
                        continue;
                    }
                };
                if envelope.event.kind() == EventKind::Heartbeat && !include_heartbeats {
                    continue;
                }
                if event_log {
                    let names = resolve_names(&bus, &mut caches, &envelope).await;
                    let line = log::format_envelope(&envelope, &names);
                    if envelope.event.kind() == EventKind::Heartbeat {
                        tracing::debug!(target: "xybot::event", "{line}");
                    } else {
                        tracing::info!(target: "xybot::event", "{line}");
                    }
                }
                let Ok(permit) = semaphore.clone().acquire_owned().await else {
                    break;
                };
                let bus = bus.clone();
                tracker_for_loop.spawn(async move {
                    let _permit = permit;
                    bus.dispatch(envelope).await;
                });
            }
            tracing::debug!("事件泵已退出");
        });

        Self { tracker, cancel }
    }

    pub async fn shutdown(&self, grace: Duration) {
        self.cancel.cancel();
        self.tracker.close();
        if tokio::time::timeout(grace, self.tracker.wait())
            .await
            .is_err()
        {
            tracing::warn!(
                grace_ms = grace.as_millis() as u64,
                "部分事件处理未在宽限期内完成，剩余任务将在进程退出时终止"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> CommandOptions {
        CommandOptions::default()
    }

    #[test]
    fn command_matches_prefix_and_args() {
        let matched = match_command("/echo hello world", "echo", &options()).unwrap();
        assert_eq!(matched.command, "echo");
        assert_eq!(matched.args, vec!["hello", "world"]);
        assert_eq!(matched.rest, "hello world");
        assert_eq!(matched.prefix, "/");

        let matched = match_command("  /ECHO done  ", "echo", &options()).unwrap();
        assert_eq!(matched.rest, "done");

        assert!(match_command("echo hello", "echo", &options()).is_none());
        assert!(match_command("/echo", "echo", &options()).is_some());
        assert!(match_command("/echo", "ech", &options()).is_none());
    }

    #[test]
    fn command_options_variants() {
        assert!(match_command("echo hi", "echo", &CommandOptions::no_prefix()).is_some());
        assert!(match_command("!echo hi", "echo", &CommandOptions::with_prefix("!")).is_some());
        let sensitive = CommandOptions {
            case_sensitive: true,
            ..Default::default()
        };
        assert!(match_command("/ECHO hi", "echo", &sensitive).is_none());
        assert!(match_command("/echo hi", "echo", &sensitive).is_some());
    }

    #[test]
    fn command_match_preserves_unicode_and_whitespace() {
        let matched = match_command("/echo 你好   世界", "echo", &options()).unwrap();
        assert_eq!(matched.args, vec!["你好", "世界"]);
        let matched = match_command("/echo", "echo", &options()).unwrap();
        assert!(matched.args.is_empty());
        assert_eq!(matched.rest, "");
    }
}
