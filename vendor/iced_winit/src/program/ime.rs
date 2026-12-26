//! macOS bridge for Iced 0.13, whose printable-key path takes only one char.
use super::{core, operation, UserInterface};
use crate::core::keyboard::{key, Event, Key, Location, Modifiers};
use crate::core::widget::{Id, Operation};

pub(super) fn focused<M, T, R: core::Renderer>(
    ui: &mut UserInterface<'_, M, T, R>,
    renderer: &R,
) -> Option<Id> {
    let mut find = operation::focusable::find_focused();
    ui.operate(renderer, &mut operation::black_box(&mut find));
    match find.finish() {
        operation::Outcome::Some(id) => Some(id),
        _ => None,
    }
}

// Reuse TextInput's whole-selection replacement as ONE on_input edit.
// These local widget events never reach subscriptions, AppKit or the OS
// clipboard. Release on both sides clears Iced's key-repeat paste cache.
pub(super) struct Commit(pub String);

impl core::Clipboard for Commit {
    fn read(&self, _: core::clipboard::Kind) -> Option<String> {
        Some(self.0.clone())
    }
    fn write(&mut self, _: core::clipboard::Kind, _: String) {}
}

pub(super) fn replacement(restore: Modifiers) -> [core::Event; 5] {
    let key = Key::Character("v".into());
    let location = Location::Standard;
    let modifiers = Modifiers::COMMAND;
    let release = Event::KeyReleased {
        key: key.clone(),
        location,
        modifiers,
    };
    [
        release.clone(),
        Event::ModifiersChanged(modifiers),
        Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: key::Physical::Code(key::Code::KeyV),
            location,
            modifiers,
            text: None,
        },
        release,
        Event::ModifiersChanged(restore),
    ]
    .map(core::Event::Keyboard)
}
