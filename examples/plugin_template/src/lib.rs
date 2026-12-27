use std::sync::OnceLock;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use xybot::event::{Event, EventEnvelope};
use xybot::external::{ExternalPlugin, PluginApi};
use xybot::message::Message;
use xybot::plugin::PluginInfo;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct EchoConfig {
    prefix: String,
}

impl Default for EchoConfig {
    fn default() -> Self {
        Self {
            prefix: "!echo".into(),
        }
    }
}

#[derive(Default)]
struct EchoPlugin {
    config: OnceLock<EchoConfig>,
}

impl ExternalPlugin for EchoPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "echo".into(),
            version: "0.1.0".into(),
            description: "引用回复 !echo 后的文本".into(),
            priority: 100,
        }
    }

    fn on_load(&self, api: &PluginApi) -> Result<()> {
        api.config.save_default(&EchoConfig::default())?;
        let config = api.config.load::<EchoConfig>()?;
        let _ = self.config.set(config);
        Ok(())
    }

    fn on_event(&self, api: &PluginApi, event: &EventEnvelope) -> Result<()> {
        let text = match &event.event {
            Event::GroupMessage(message) => message.text(),
            Event::PrivateMessage(message) => message.text(),
            _ => return Ok(()),
        };
        let text = text.trim();
        let prefix = self
            .config
            .get()
            .map(|config| config.prefix.as_str())
            .unwrap_or("!echo");
        if let Some(rest) = text.strip_prefix(prefix) {
            let rest = rest.trim();
            if !rest.is_empty() {
                api.message
                    .quote(event, Message::from_text(rest))
                    .map_err(|error| anyhow::anyhow!(error))?;
            }
        }
        Ok(())
    }
}

xybot::export_plugin!(EchoPlugin);
