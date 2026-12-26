use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::api::Api;
use crate::bot::Bot;
use crate::config::{Config, ConnectionMode};
use crate::error::Result;
use crate::event::{CommandMatch, Event, EventBus, EventContext, EventKind, EventPayload, EventPump};
use crate::logging;
use crate::plugin::{Plugin, PluginManager};

type SetupFn = Box<dyn FnOnce(&EventBus, &Bot) + Send>;


pub struct AppBuilder {
    config: Option<Config>,
    config_path: Option<PathBuf>,
    extra_plugins: Vec<Box<dyn Plugin>>,
    setups: Vec<SetupFn>,
}

impl Default for AppBuilder {
    fn default() -> Self {
        Self {
            config: None,
            config_path: None,
            extra_plugins: Vec::new(),
            setups: Vec::new(),
        }
    }
}

impl AppBuilder {

    pub fn config(mut self, config: Config) -> Self {
        self.config = Some(config);
        self
    }


    pub fn config_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.config_path = Some(path.into());
        self
    }


    pub fn plugin<P: Plugin + 'static>(mut self, plugin: P) -> Self {
        self.extra_plugins.push(Box::new(plugin));
        self
    }


    pub fn setup<F>(mut self, setup: F) -> Self
    where
        F: FnOnce(&EventBus, &Bot) + Send + 'static,
    {
        self.setups.push(Box::new(setup));
        self
    }


    pub fn on<P, F, Fut>(mut self, handler: F) -> Self
    where
        P: EventPayload,
        F: Fn(EventContext, Arc<P>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        self.setups.push(Box::new(move |bus, _bot| {
            bus.on::<P, F, Fut>(handler);
        }));
        self
    }


    pub fn command<F, Fut>(mut self, command: impl Into<String>, handler: F) -> Self
    where
        F: Fn(EventContext, CommandMatch) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        let command = command.into();
        self.setups.push(Box::new(move |bus, _bot| {
            bus.command(&command, handler);
        }));
        self
    }


    pub fn middleware<F, Fut>(mut self, middleware: F) -> Self
    where
        F: Fn(EventContext, Arc<crate::event::EventEnvelope>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<crate::event::MiddlewareControl>> + Send + 'static,
    {
        self.setups.push(Box::new(move |bus, _bot| bus.use_middleware(middleware)));
        self
    }


    pub async fn run(self) -> Result<()> {
        App::assemble(self).await?.run().await
    }


    pub async fn run_until<F: Future<Output = ()>>(self, shutdown: F) -> Result<()> {
        App::assemble(self).await?.run_until(shutdown).await
    }
}


pub struct App {
    config: Config,
    bot: Bot,
    bus: EventBus,
    pump: EventPump,
    manager: Arc<PluginManager>,
}

impl App {

    pub fn builder() -> AppBuilder {
        AppBuilder::default()
    }


    pub async fn assemble(builder: AppBuilder) -> Result<Self> {

        let config = match builder.config {
            Some(config) => {
                config.validate()?;
                config
            }
            None => {
                let path = builder
                    .config_path
                    .unwrap_or_else(Config::default_path);

                crate::setup::ensure_config(&path, true).await?
            }
        };
        logging::init(&config.logging);
        tracing::info!(version = env!("CARGO_PKG_VERSION"), "xybot 启动");


        let (api, events_rx) = Api::bind(config.clone()).await?;
        let bot = Bot::with_message_format(api, config.connection.message_format);
        let bus = EventBus::new(bot.clone())
            .with_handler_timeout(Duration::from_millis(config.events.handler_timeout_ms));


        bus.on_kind(EventKind::Lifecycle, |_ctx, envelope| async move {
            if let Event::Lifecycle(lifecycle) = &envelope.event {
                tracing::info!(
                    self_id = lifecycle.self_id,
                    sub_type = %lifecycle.sub_type,
                    "协议端生命周期事件"
                );
            }
            Ok(())
        });


        for setup in builder.setups {
            setup(&bus, &bot);
        }


        let mut manager = PluginManager::new(bot.clone())
            .with_hook_timeout(Duration::from_millis(config.plugins.hook_timeout_ms))
            .with_plugin_paths(&config.plugins.config_root, &config.plugins.data_root);
        match crate::external::load_plugins(std::path::Path::new(&config.plugins.directory)) {
            Ok(plugins) => {
                for plugin in plugins {
                    manager.register(plugin);
                }
            }
            Err(error) => {
                tracing::error!(%error, directory = %config.plugins.directory, "加载外部插件失败");
            }
        }
        for plugin in builder.extra_plugins {
            manager.register(plugin);
        }
        manager.initialize(&config.plugins).await;
        let manager = Arc::new(manager);
        manager.subscribe(&bus);


        let pump = EventPump::spawn(events_rx, bus.clone(), &config.events);

        Ok(Self { config, bot, bus, pump, manager })
    }


    pub fn bot(&self) -> &Bot {
        &self.bot
    }


    pub fn bus(&self) -> &EventBus {
        &self.bus
    }


    pub fn plugins(&self) -> &Arc<PluginManager> {
        &self.manager
    }


    pub fn config(&self) -> &Config {
        &self.config
    }


    pub async fn start(&self) -> Result<()> {
        tracing::info!(
            enabled = ?self.manager.enabled_names(),
            "插件已就绪"
        );
        match self.config.connection.mode {
            ConnectionMode::Forward => {
                let url = self
                    .config
                    .connection
                    .forward_url()
                    .map(|mut url| {
                        url.set_query(None);
                        url.to_string()
                    })
                    .unwrap_or_else(|_| self.config.connection.url.clone());
                tracing::info!(%url, "正向 WebSocket 模式，等待连接协议端；按 Ctrl+C 退出");
            }
            ConnectionMode::Reverse => {
                tracing::info!(
                    bind = %self.config.connection.reverse.bind,
                    path = %self.config.connection.reverse.path,
                    "反向 WebSocket 模式，等待协议端拨入；按 Ctrl+C 退出"
                );
            }
        }
        Ok(())
    }


    pub async fn run(self) -> Result<()> {
        self.run_until(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
    }


    pub async fn run_until<F: Future<Output = ()>>(self, shutdown: F) -> Result<()> {
        self.start().await?;
        shutdown.await;
        tracing::info!("收到退出信号");
        self.shutdown().await;
        Ok(())
    }


    pub async fn shutdown(self) {
        tracing::info!("正在关停…");
        self.pump
            .shutdown(Duration::from_millis(self.config.events.shutdown_grace_ms))
            .await;
        self.bot.raw().transport().close();
        self.manager.shutdown().await;
        tracing::info!("已退出");
    }
}
