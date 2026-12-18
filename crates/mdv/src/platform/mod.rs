//! Operating-system specifics. Windows is the real target; the fallbacks let
//! the viewer build and run elsewhere for development.

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
mod other;
#[cfg(not(windows))]
pub use other::*;
