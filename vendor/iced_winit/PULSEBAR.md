# PulseBar patch

This is the MIT-licensed crates.io iced_winit 0.13.0 release
(SHA-256 f44cd4e1c594b6334f409282937bf972ba14d31fedf03c23aa595d982a2fda28).
Only src/program.rs changes. On macOS use winit's public
EventLoopBuilderExtMacOS::with_default_menu(false) on the builder inside run.
An LSUIElement utility has its own status menu. Building a second, hidden
application menu loads the system Writing Tools frameworks during startup.
Do not disable the tray-icon menu or the keyboard handlers in the desktop app.

For updates, compare src against the pristine crate, then remove this patch
and use an upstream builder option once available. The two deprecated
try_next calls belong to the unchanged upstream event loop.

Since PulseBar 0.2.7 the macOS Program::key_equivalent hook receives the
unmodified character and modifiers before the event enters the widget
queue. Returning None preserves normal handling. A claimed press queues
one message and consumes repeats without generating extra actions.
Keep this hook or an equivalent pre-dispatch path when updating Iced.
A subscription listener alone runs after TextInput has edited its value.

Since 0.2.8 the macOS adapter also discards printable text on Command
presses while retaining key events for widget editing and navigation.
The application can synchronously query the focused ID for undo/redo.
Option-only events and input method commits keep their original text.

Since 0.2.9 macOS enables Winit IME for a focused, identified field.
Only a nonempty commit reaches TextInput. Iced 0.13 consumes just one
scalar from a printable key, so the bridge uses its complete replacement
path with a private in-memory Clipboard and widget-local events. No OS
clipboard or global keystrokes are involved. Keep the focus and selection
tests when replacing this bridge with upstream IME support.
