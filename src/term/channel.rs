use std::sync::{Arc, Mutex};

use alacritty_terminal::event_loop::{EventLoopSender, Msg};

#[derive(Clone)]
pub struct PtyChannel(Arc<Mutex<Option<EventLoopSender>>>);

impl PtyChannel {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(None)))
    }

    pub fn bind(&self, tx: EventLoopSender) {
        *self.0.lock().unwrap() = Some(tx);
    }

    pub fn send(&self, bytes: Vec<u8>) {
        if let Some(tx) = self.0.lock().unwrap().as_ref() {
            let _ = tx.send(Msg::Input(bytes.into()));
        }
    }
}
