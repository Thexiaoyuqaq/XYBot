use xybot::app::App;
use xybot::event::{GroupMessageEvent, MiddlewareControl};
use xybot::message::Message;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    App::builder()
        .on::<GroupMessageEvent, _, _>(|ctx, event| async move {
            if event.text().trim() == "ping" {
                ctx.reply(Message::from_text("pong")).await?;
            }
            Ok(())
        })

        .command("quote", |ctx, matched| async move {
            ctx.quote(Message::from_text(matched.rest)).await?;
            Ok(())
        })

        .middleware(|_ctx, envelope| async move {
            tracing::debug!(kind = ?envelope.event.kind(), "收到事件");
            Ok(MiddlewareControl::Continue)
        })
        .run()
        .await?;
    Ok(())
}
