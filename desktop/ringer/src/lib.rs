//! Keeps the alarms and timers and makes them ring, with no window open and on a locked screen.
//!
//! The program `pikko-ringer` is the only one that writes them. It looks at the clock, plays the
//! sound and answers on the session bus ([`service`]). It has no window and never shows
//! anything: the desktop and the lock screen do, through [`client`]. The rules themselves are in
//! `pikko_apps_core::clock`, where a test can pretend what time it is.

pub mod client;
pub mod now;
pub mod service;
pub mod sound;
pub mod store;

pub const NAME: &str = "org.pikkoos.Ringer1";
pub const PATH: &str = "/org/pikkoos/Ringer1";
