//! Hosts File Editor and its kin are windows of their own: while one is enabled, PowerToys' events
//! open it.
use super::{Cx, Module};
use crate::{editors::{self, Editor}, settings::Props, sys::Event};

pub struct Launcher {
    cx: Cx,
    editor: Editor,
}

impl Launcher {
    pub fn new(cx: Cx, editor: Editor) -> Self {
        Self { cx, editor }
    }
}

impl Module for Launcher {
    fn configure(&mut self, _: &Props) {}

    /// Signal 0 opens it as we are, signal 1 as administrator.
    fn event(&mut self, ev: &Event) {
        if let Event::Hotkey { id, .. } = *ev {
            editors::open(self.editor, &self.cx.store.root, self.cx.private, Some(id == 1));
        }
    }
}
