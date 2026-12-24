//! Clipboard access via the terminal's OSC 52 escape sequence.
//!
//! OSC 52 asks the terminal emulator itself to set the system clipboard, rather than
//! going through a platform clipboard API. That keeps the content in the clipboard
//! after Terminalist exits (unlike, say, X11's cut-buffer ownership model) and works
//! over SSH, at the cost of needing a terminal (and multiplexer, if any) that supports
//! it. Most modern emulators do; tmux needs `allow-passthrough` turned on.

use crossterm::clipboard::CopyToClipboard;
use crossterm::execute;
use std::io;

/// Copy `text` to the system clipboard by writing an OSC 52 sequence to stdout.
pub fn copy_to_clipboard(text: &str) -> io::Result<()> {
    execute!(io::stdout(), CopyToClipboard::to_clipboard_from(text))
}
