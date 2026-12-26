use anyhow::Result;
use xybot::event::{Event, EventEnvelope};
use xybot::external::{ExternalPlugin, PluginApi};
use xybot::message::Message;
use xybot::plugin::PluginInfo;

#[derive(Default)]
struct EchoPlugin;

impl ExternalPlugin for EchoPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "echo".into(),
            version: "0.1.0".into(),
            description: "引用回复 !echo 后的文本".into(),
            priority: 100,
        }
    }

    fn default_config(&self) -> Option<toml::Value> {
        Some(toml::from_str("prefix = \"!echo\"\n").unwrap())
    }

    fn on_event(&self, api: &PluginApi, event: &EventEnvelope) -> Result<()> {
        let text = match &event.event {
            Event::GroupMessage(message) => message.text(),
            Event::PrivateMessage(message) => message.text(),
            _ => return Ok(()),
        };
        let text = text.trim();
        if let Some(rest) = text.strip_prefix("!echo ") {
            api.quote(event, Message::from_text(rest.trim()))
                .map_err(|error| anyhow::anyhow!(error))?;
        }
        Ok(())
    }
}

xybot::export_plugin!(EchoPlugin);
