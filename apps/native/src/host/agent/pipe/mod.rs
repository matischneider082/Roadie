//! The line between `roadie-mcp` and the running app, closed to everybody but the user both belong to.
//!
//! On Windows it is a named pipe that other users, other computers and programs in a sandbox cannot open. On
//! macOS and Linux it is a socket in a folder that only this user can enter, and each side asks the system who
//! is at the other end.
//!
//! * [`name`]: where it is, one per user.
//! * [`Door`]: the app's side. [`Door::next`] waits for the next [`Visitor`].
//! * [`connect`]: the program's side, a [`Line`] to the app.

#[cfg(unix)]
#[path = "unix.rs"]
mod imp;
#[cfg(windows)]
#[path = "windows.rs"]
mod imp;

pub use imp::{connect, name, Door, Line, Visitor};

/// AI apps connected at the same time.
pub const MOST: usize = 16;
