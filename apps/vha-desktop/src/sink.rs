//! Event bridge between core threads and the Dioxus UI.
//!
//! Core jobs emit through [`vha_core::EventSink`] from arbitrary threads.
//! [`ChannelSink`] forwards each emission into a single unbounded mpsc
//! channel; the App's `use_future` recv loop owns the receiver and routes
//! events into Signals (in the Dioxus runtime, never from a worker thread).
//! The unbounded channel preserves emission order and `send` never blocks,
//! so core threads can never stall on the UI.

use std::path::Path;
use std::sync::{Arc, Mutex};

use serde_json::Value;
use tokio::sync::mpsc;

/// One core emission: `(channel name, args)` — the same wire shape the
/// Tauri shell forwarded to the frontend as `Value::Array(args)`.
pub type EventMessage = (String, Vec<Value>);

/// Receiver slot handed to the App through context: the receiver is taken
/// out exactly once by the App's recv loop.
pub type EventReceiverSlot = Arc<Mutex<Option<mpsc::UnboundedReceiver<EventMessage>>>>;

/// Send half of the event bridge. Safe to call from any core thread:
/// failures (receiver dropped) are logged with `eprintln!` only — this
/// never panics and never blocks.
pub struct ChannelSink {
    tx: mpsc::UnboundedSender<EventMessage>,
}

impl ChannelSink {
    pub fn new(tx: mpsc::UnboundedSender<EventMessage>) -> Self {
        Self { tx }
    }
}

impl vha_core::EventSink for ChannelSink {
    fn emit(&self, channel: &str, args: Vec<Value>) {
        if let Err(error) = self.tx.send((channel.to_string(), args)) {
            eprintln!(
                "ChannelSink: receiver dropped, dropping event '{channel}': {error}"
            );
        }
    }
}

/// No-op [`vha_core::AssetAccess`]: the shell's media protocol resolves
/// only files inside the currently open hub, so no per-directory grant is
/// needed (Task 3 wires the actual `vha-media` handler).
pub struct NoopAssetAccess;

impl vha_core::AssetAccess for NoopAssetAccess {
    fn allow_directory(&self, _dir: &Path) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vha_core::EventSink as _;

    #[test]
    fn emit_after_receiver_drop_does_not_panic() {
        let (tx, rx) = mpsc::unbounded_channel::<EventMessage>();
        let sink = ChannelSink::new(tx);
        drop(rx);
        // Must be a logged no-op, never a panic.
        sink.emit("show-msg-dialog", vec![Value::String("t".to_string())]);
    }

    #[test]
    fn emit_delivers_channel_and_args_in_order() {
        let (tx, mut rx) = mpsc::unbounded_channel::<EventMessage>();
        let sink = ChannelSink::new(tx);
        sink.emit("import-progress-update", vec![Value::from(1)]);
        sink.emit("show-msg-dialog", vec![Value::from(2)]);
        let first = rx.try_recv().expect("first event");
        let second = rx.try_recv().expect("second event");
        assert_eq!(first.0, "import-progress-update");
        assert_eq!(second.0, "show-msg-dialog");
    }
}
