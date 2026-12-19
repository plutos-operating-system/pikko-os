//! The Apps grid, drawn as the launchpad (boards LaunchAll and LaunchFind):
//! every app in sections over the wallpaper, opened by the command bar's
//! "Apps" or the home's All apps. The dock's All apps opens the same surface
//! its other way, as the side panel (board LaunchSide): a white panel at the
//! left of the screen, over the windows, with no tint over the rest; its own
//! All apps turns it into the whole grid on the page itself. A panel ([`super::panel`]) on the
//! screen in use, page `pikko://shell/appsgrid/`. Its view is freed as soon
//! as it closes (0 at rest): `panel::frees_at_once`.
//!
//! - "Built in": the apps Pikko ships (`X-Pikko-Builtin=true` entries).
//!   "Made by you" and "From the web" show only when they have apps (agentd
//!   phase 2).
//! - Open starts the app (`AppsLaunch`); each tile's pin switch writes
//!   `pinned-apps`, which the dock follows. Only made and web apps can be
//!   removed, and the page asks first.
//! - Typing in its search pill finds apps by name on the page itself; Return
//!   opens the first one found (`AppsLaunch`). Nothing is sent while typing.
//! - "Get more apps" shows only when the App Store is installed.
//!
//! App names are outside text: plain and short from the host, text nodes
//! only on the page ([`crate::services::appsource`]).

/// The layer-shell namespace of the Apps grid.
pub const NAMESPACE: &str = "pikko-appsgrid";

/// What follows the page's address when it opens as the side panel; the
/// whole grid has nothing.
pub const SIDE_QUERY: &str = "?side=1";

/// What follows the page's address: the side panel's query, or nothing for
/// the whole grid.
pub fn page_query(side: bool) -> &'static str {
    if side { SIDE_QUERY } else { "" }
}

/// Whether the page at `uri` is the side panel (its query), not the whole
/// grid.
pub fn is_side_page(uri: &str) -> bool {
    uri.split_once('?')
        .is_some_and(|(_, q)| q.split('&').any(|p| p == "side=1"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_side_panel_is_the_grid_page_with_its_query() {
        assert_eq!(page_query(true), "?side=1");
        assert_eq!(page_query(false), "");
        // The page reads exactly this (ui/src/surfaces/appsgrid/index.tsx).
        assert!(SIDE_QUERY.starts_with('?'));
        assert_eq!(SIDE_QUERY.split_once('='), Some(("?side", "1")));
    }

    #[test]
    fn a_page_is_the_side_panel_only_by_its_query() {
        assert!(is_side_page("pikko://shell/appsgrid/?side=1"));
        assert!(is_side_page("pikko://shell/appsgrid/index.html?side=1"));
        assert!(!is_side_page("pikko://shell/appsgrid/"));
        assert!(!is_side_page("pikko://shell/appsgrid/index.html"));
        assert!(!is_side_page("pikko://shell/appsgrid/?side=0"));
        assert!(!is_side_page("pikko://shell/appsgrid/?inside=1"));
        // Both ways round: what the host loads is what it reads back.
        assert!(is_side_page(&format!(
            "pikko://shell/appsgrid/{}",
            page_query(true)
        )));
        assert!(!is_side_page(&format!(
            "pikko://shell/appsgrid/{}",
            page_query(false)
        )));
    }
}
