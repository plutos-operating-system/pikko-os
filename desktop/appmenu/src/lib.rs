//! App menus over D-Bus (ruling 15).
//!
//! The shell owns `org.pikkoos.AppMenu1` at `/org/pikkoos/AppMenu1` with
//! `Publish(app_id, groups_json)` and `Withdraw(app_id)`. A built-in app
//! exports `org.pikkoos.AppMenuClient1` at `/org/pikkoos/AppMenuClient1` with
//! `Activate(item_id)`, which the shell calls on the app that published the
//! menu and on no one else.
//!
//! [`server::AppMenuServer`] refuses callers that are not the built-in apps
//! (the resolved `/proc/<pid>/exe`, see [`server::ExeCheck`]), `app_id`s other
//! than the fixed ones, and menus that fail
//! [`pikko_apps_core::appmenu::validate`]. [`client::AppMenuClient`] is the
//! apps' side.

pub mod client;
pub mod server;

pub use pikko_apps_core::appmenu::{MenuError, MenuGroup, MenuItem, validate};

/// The shell's bus name.
pub const BUS_NAME: &str = "org.pikkoos.AppMenu1";
/// Where the shell's object is.
pub const SERVER_PATH: &str = "/org/pikkoos/AppMenu1";
/// The shell's interface.
pub const SERVER_INTERFACE: &str = "org.pikkoos.AppMenu1";
/// Where an app's object is.
pub const CLIENT_PATH: &str = "/org/pikkoos/AppMenuClient1";
/// An app's interface.
pub const CLIENT_INTERFACE: &str = "org.pikkoos.AppMenuClient1";
