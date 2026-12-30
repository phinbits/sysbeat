//! What a command gets on its standard input. A command need not read it, so a thread of its own
//! writes: it may wait for good, until the command and all it started is stopped.

use std::io::Write;
use std::process::ChildStdin;
use std::sync::{Arc, PoisonError};

use super::Shared;

impl Shared {
    /// Writes the newest line, and every change to it, for as long as the run `ended` counts lasts.
    pub(super) fn feed(self: Arc<Self>, mut input: ChildStdin, ended: u64) {
        std::thread::spawn(move || {
            let mut written = None;
            while let Some(line) = self.next_input(&written, ended) {
                // It closed its input, which it may.
                if input.write_all(line.as_bytes()).is_err() {
                    break;
                }
                written = Some(line);
            }
        });
    }

    /// `None` once the run is over.
    fn next_input(&self, written: &Option<String>, ended: u64) -> Option<String> {
        let same = |state: &mut super::State| {
            !state.stopped && state.ended == ended && state.input == *written
        };
        let waited = self.fed.wait_while(self.lock(), same);
        let state = waited.unwrap_or_else(PoisonError::into_inner);
        let over = state.stopped || state.ended != ended;
        state.input.clone().filter(|_| !over)
    }

    pub(super) fn end_input(&self) {
        self.lock().ended += 1;
        self.fed.notify_all();
    }
}
