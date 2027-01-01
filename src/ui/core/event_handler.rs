use crossterm::event::{poll, Event, KeyEvent, KeyEventKind, MouseEvent};
use std::time::Duration;

/// Wait for the next terminal event, or return a `Tick` when the terminal is idle.
pub async fn next_event() -> anyhow::Result<EventType> {
    // Crossterm's poll is blocking, so keep it off the async workers. Waiting on a
    // Tokio timer here can stall the whole UI when a slow poll misses the timer tick
    // (tokio-rs/tokio#6315); a blocking poll is woken directly by the OS instead.
    tokio::task::spawn_blocking(|| {
        if poll(Duration::from_millis(100))? {
            match crossterm::event::read()? {
                // Some terminals (Windows, kitty) report key releases too; only the
                // press should reach the UI, or every key would fire twice.
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    return Ok(EventType::Key(key));
                }
                Event::Mouse(mouse) => {
                    return Ok(EventType::Mouse(mouse));
                }
                Event::Resize(w, h) => return Ok(EventType::Resize(w, h)),
                _ => return Ok(EventType::Other),
            }
        }

        Ok(EventType::Tick)
    })
    .await?
}

#[derive(Debug, Clone)]
pub enum EventType {
    Key(KeyEvent),
    Mouse(MouseEvent),
    Resize(u16, u16),
    Tick,
    Other,
}
