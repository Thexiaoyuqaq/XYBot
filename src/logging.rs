use tracing_subscriber::EnvFilter;

use crate::config::LoggingConfig;


pub fn init(cfg: &LoggingConfig) {
    let filter = std::env::var("XYBOT_LOG")
        .ok()
        .and_then(|value| EnvFilter::try_new(value).ok())
        .or_else(|| EnvFilter::try_new(&cfg.level).ok())
        .unwrap_or_else(|| EnvFilter::new("info"));

    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true)
        .with_thread_names(false)
        .with_line_number(false);

    if cfg.pretty {
        let _ = builder.pretty().try_init();
    } else {
        let _ = builder.try_init();
    }
}
