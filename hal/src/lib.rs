#![cfg_attr(not(test), no_std)]
// Register handles are plain constructors for now; ownership is revisited when porting to RP2350.
#![allow(clippy::new_without_default)]

pub mod clock;
pub mod gpio;
pub mod resets;
pub mod sio;
pub mod systick;
pub mod uart;
