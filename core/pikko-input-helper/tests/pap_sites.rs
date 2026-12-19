//! Rights per site in the helper (Task 44a): a browser's page is read by
//! the site its browser reports, a page of another site inside it is one
//! closed node, and nothing lands on a page whose site may not be used.
//! The helper is a binary crate, so the modules are included from `src/`;
//! the bus is the recording fixture reader.
#![allow(dead_code, unused_imports)]

#[path = "../src/logic.rs"]
mod logic;
#[path = "../src/pap/mod.rs"]
mod pap;
#[path = "support/pikko_mods.rs"]
mod pikko;
#[path = "../src/walk.rs"]
mod walk;

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use pap::bridge::{BridgeCtx, BridgeRead, Caps, bridge_windows};
use pap::bridge_act::{BridgeBus, BridgeJob, BridgeRate, BusDone, Call, Gate, act, run};
use pap::desktop::{Desktop, View};
use pap::ids::IdAlloc;
use pap::invoke::{Decided, NO_ACT_SITE_WORDS, site_refusal};
use pap::serve::serve;
use pap_schema::decode_frame;
use pap_tree::{Mirror, Node, NodeValue, RectI, Risk, Role, Shape, States};
use pikko::atspi::{AtspiTree, FixtureAtspi, NodeRef};
use pikko::windows::CompWindow;
use pikko_agent::computer::pap::{PapInvokeOutcome, PapRead, PapScope};
use pikko_agent::computer::{HelperError, NeverShow, Point, Rect};
use serde_json::{Value, json};

const SCREENS: &[Rect] = &[Rect {
    x: 0.0,
    y: 0.0,
    width: 1440.0,
    height: 900.0,
}];
const FIREFOX: &str = "firefox";
const MAIL: &str = "https://mail.example.com";
/// The page's whole address: never sent, only its site.
const ADDRESS: &str = "https://mail.example.com/inbox/42?token=SECRET";
const TITLE: &str = "Inbox - Mail";
/// The rights of a yes: see, see text, act, teach.
const YES: u8 = 23;

fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect {
        x,
        y,
        width: w,
        height: h,
    }
}

fn firefox_window() -> CompWindow {
    CompWindow {
        id: 5,
        pid: 7,
        app_id: FIREFOX.into(),
        title: format!("{TITLE} - Mozilla Firefox"),
        rect: r(100.0, 50.0, 480.0, 360.0),
        output: "HEADLESS-1".into(),
        stacking: 0,
        state: 1,
    }
}

fn scope(pid: i32) -> Option<String> {
    (pid == 7).then(|| FIREFOX.to_string())
}

fn el(role: &str, name: &str, states: &[&str], y: i32, kids: Value) -> Value {
    json!({"role": role, "name": name, "states": states,
           "extents": {"x": 10, "y": y, "width": 400, "height": 20}, "children": kids})
}

/// A browser: its tab, its address bar, and the page (`url`, none for
/// None) with a button, a field and a frame of `frame_url`.
fn browser(url: Option<&str>, frame_url: Option<&str>) -> String {
    let mut field = el(
        "entry",
        "Search mail",
        &["editable", "sensitive"],
        60,
        json!([]),
    );
    field["value"] = json!("invoice");
    let mut compose = el(
        "push button",
        "Compose",
        &["sensitive", "showing"],
        30,
        json!([]),
    );
    compose["actions"] = json!(["press"]);
    let mut ad_button = el(
        "push button",
        "Win a prize",
        &["sensitive", "showing"],
        110,
        json!([]),
    );
    ad_button["actions"] = json!(["press"]);
    let mut frame_doc = el(
        "document web",
        "Ad",
        &["sensitive"],
        100,
        json!([ad_button]),
    );
    if let Some(u) = frame_url {
        frame_doc["doc_url"] = json!(u);
    }
    let frame = el(
        "internal frame",
        "",
        &["sensitive"],
        100,
        json!([frame_doc]),
    );
    let mut page = el(
        "document web",
        TITLE,
        &["sensitive", "showing"],
        20,
        json!([compose, field, frame]),
    );
    if let Some(u) = url {
        page["doc_url"] = json!(u);
    }
    let mut address = el("entry", "Address", &["editable", "sensitive"], 0, json!([]));
    address["value"] = json!(ADDRESS.trim_start_matches("https://"));
    let tab = el("page tab", TITLE, &["sensitive"], 0, json!([]));
    let tabs = el("page tab list", "", &["sensitive"], 0, json!([tab]));
    json!({"apps": [{"name": "Firefox", "pid": 7, "root": {
        "role": "application", "name": "Firefox", "states": [], "extents": null,
        "children": [{
            "role": "frame", "name": format!("{TITLE} - Mozilla Firefox"),
            "states": ["sensitive", "showing"],
            "extents": {"x": 0, "y": 0, "width": 480, "height": 360},
            "children": [tabs, address, page]
        }]
    }}]})
    .to_string()
}

fn sites(list: &[(&str, u8)]) -> HashMap<String, u8> {
    list.iter().map(|(s, r)| (s.to_string(), *r)).collect()
}

/// One bridge read with the session's site rights `given` (None: none yet).
/// The page is the first document in it (reading order is breadth first).
fn read(json: &str, given: Option<&HashMap<String, u8>>) -> Vec<Node> {
    let reader = FixtureAtspi::from_json(json).expect("fixture");
    let windows = [firefox_window()];
    let mut tree = AtspiTree::new(reader, windows.to_vec());
    let never_show = NeverShow::default();
    let mut cx = BridgeCtx::new(&never_show, SCREENS).with_sites(given);
    let mut ids = IdAlloc::new();
    let out = bridge_windows(Some(&mut tree), &windows, &scope, &mut ids, &mut cx);
    match out.into_iter().next().expect("one window").1 {
        BridgeRead::Read(nodes, _) => nodes,
        other => panic!("not read: {other:?}"),
    }
}

fn page(nodes: &[Node]) -> &Node {
    nodes
        .iter()
        .find(|n| n.role == Role::RootWebArea)
        .unwrap_or_else(|| panic!("no page in {nodes:#?}"))
}

/// Every string a node carries, for "is this anywhere" checks.
fn strings(nodes: &[Node]) -> Vec<String> {
    nodes
        .iter()
        .flat_map(|n| {
            [
                Some(n.name.clone()),
                Some(n.description.clone()),
                n.value_text().map(str::to_string),
                n.key.clone(),
            ]
        })
        .flatten()
        .filter(|s| !s.is_empty())
        .collect()
}

fn has_name(nodes: &[Node], name: &str) -> bool {
    nodes.iter().any(|n| n.name == name)
}

#[test]
fn browser_without_a_document_url_is_hidden_in_the_text_loop() {
    // No address at all: no site, closed, whatever rights there are.
    let nodes = read(&browser(None, None), Some(&sites(&[(MAIL, YES)])));
    let p = page(&nodes);
    assert!(p.states.contains(States::HIDDEN));
    assert!(p.children.is_empty() && p.site.is_none() && p.name.is_empty());
    assert!(!has_name(&nodes, "Compose"), "nothing of the page is read");
    // Its title goes from the window and its tab too.
    assert!(
        !strings(&nodes).iter().any(|s| s.contains(TITLE)),
        "{:?}",
        strings(&nodes)
    );
    // The browser's own parts stay.
    assert!(has_name(&nodes, "Address"));
    // An address that is no site (a file, the browser's own page): the same.
    for url in [
        "file:///home/me/inbox.html",
        "about:preferences",
        "http://mail.example.com/",
    ] {
        let nodes = read(&browser(Some(url), None), Some(&sites(&[(MAIL, YES)])));
        let p = page(&nodes);
        assert!(
            p.states.contains(States::HIDDEN) && p.site.is_none(),
            "{url}"
        );
        assert!(!has_name(&nodes, "Compose"), "{url}");
    }
    // And with no rights given yet (no text-loop session), no page is read.
    let nodes = read(&browser(Some(ADDRESS), None), None);
    assert!(page(&nodes).states.contains(States::HIDDEN));
    assert!(!has_name(&nodes, "Compose"));
}

#[test]
fn denied_site_is_hidden_and_its_title_too() {
    for given in [
        sites(&[]),
        sites(&[(MAIL, 16)]),
        sites(&[("https://example.com", YES)]),
    ] {
        let nodes = read(&browser(Some(ADDRESS), None), Some(&given));
        let p = page(&nodes);
        // One closed node, with its site so agentd can ask about it.
        assert!(p.states.contains(States::HIDDEN), "{given:?}");
        assert_eq!(p.site.as_deref(), Some(MAIL));
        assert!(p.children.is_empty() && p.name.is_empty() && p.actions.is_empty());
        assert!(!has_name(&nodes, "Compose") && !has_name(&nodes, "Search mail"));
        // Its title: not on the window, not on its tab; its host and
        // address not in the address bar either.
        let all = strings(&nodes);
        assert!(!all.iter().any(|s| s.contains(TITLE)), "{all:?}");
        assert!(
            !all.iter().any(|s| s.contains("mail.example.com")),
            "{all:?}"
        );
        assert!(has_name(&nodes, "Address"), "the bar itself stays");
    }
}

#[test]
fn allowed_site_is_read_with_its_site_and_never_the_address() {
    let nodes = read(&browser(Some(ADDRESS), None), Some(&sites(&[(MAIL, YES)])));
    let p = page(&nodes);
    assert!(!p.states.contains(States::HIDDEN));
    assert_eq!(p.site.as_deref(), Some(MAIL));
    assert!(has_name(&nodes, "Compose"));
    let search = nodes.iter().find(|n| n.name == "Search mail").unwrap();
    assert_eq!(search.value, Some(NodeValue::Text("invoice".into())));
    // The address bar shows the site's host, never the path or query.
    let all = strings(&nodes);
    assert!(
        !all.iter()
            .any(|s| s.contains("token=SECRET") || s.contains("/inbox/42")),
        "{all:?}"
    );
    // Without see text for the site, nothing in the page has a value.
    let nodes = read(
        &browser(Some(ADDRESS), None),
        Some(&sites(&[(MAIL, 1 | 4)])),
    );
    assert!(has_name(&nodes, "Compose"));
    let search = nodes.iter().find(|n| n.name == "Search mail").unwrap();
    assert_eq!(search.value, None);
}

#[test]
fn foreign_frame_is_one_closed_node() {
    let given = sites(&[(MAIL, YES), ("https://ads.example.net", YES)]);
    let nodes = read(
        &browser(Some(ADDRESS), Some("https://ads.example.net/slot?id=9")),
        Some(&given),
    );
    // A yes to the page (and even to the frame's site) is no yes to the frame.
    let frame = nodes
        .iter()
        .find(|n| n.name == "Part of this page belongs to ads.example.net")
        .unwrap_or_else(|| panic!("no closed frame in {nodes:#?}"));
    assert!(frame.states.contains(States::HIDDEN));
    assert!(frame.children.is_empty() && frame.actions.is_empty() && frame.site.is_none());
    assert!(!has_name(&nodes, "Win a prize") && !has_name(&nodes, "Ad"));
    assert!(!strings(&nodes).iter().any(|s| s.contains("slot?id=9")));
    // A frame with no site is closed too, and says so.
    let nodes = read(
        &browser(Some(ADDRESS), Some("data:text/html,hi")),
        Some(&given),
    );
    assert!(has_name(&nodes, "Part of this page can't be read"));
    assert!(!has_name(&nodes, "Win a prize"));
    // A frame of the page's own site is read as the page.
    let nodes = read(
        &browser(Some(ADDRESS), Some("https://mail.example.com/frame")),
        Some(&given),
    );
    assert!(has_name(&nodes, "Win a prize"));
}

#[test]
fn never_show_site_is_closed_without_its_site() {
    let url = "https://vault.bitwarden.com/#/vault";
    let nodes = read(
        &browser(Some(url), None),
        Some(&sites(&[("https://vault.bitwarden.com", YES)])),
    );
    let p = page(&nodes);
    assert!(p.states.contains(States::HIDDEN));
    assert_eq!(p.site, None, "a never-show site isn't even named");
    assert!(!has_name(&nodes, "Compose"));
}

#[test]
fn navigation_rechecks_the_site() {
    // One reader, read twice as a session does, the app saying nothing in
    // between: the page's address is read again all the same.
    let reader = FixtureAtspi::from_json(&browser(Some(ADDRESS), None)).expect("fixture");
    let windows = [firefox_window()];
    let mut tree = AtspiTree::new(reader, windows.to_vec());
    tree.reader_mut().listen();
    let never_show = NeverShow::default();
    let given = sites(&[(MAIL, YES)]);
    let mut ids = IdAlloc::new();
    let mut read_once = |tree: &mut AtspiTree<FixtureAtspi>| {
        let mut cx = BridgeCtx::new(&never_show, SCREENS).with_sites(Some(&given));
        match bridge_windows(Some(tree), &windows, &scope, &mut ids, &mut cx)
            .into_iter()
            .next()
            .unwrap()
            .1
        {
            BridgeRead::Read(nodes, _) => nodes,
            other => panic!("not read: {other:?}"),
        }
    };
    let first = read_once(&mut tree);
    assert_eq!(page(&first).site.as_deref(), Some(MAIL));
    assert!(has_name(&first, "Compose"));
    let doc = tree.reader_mut().find("document web", TITLE).unwrap();
    tree.reader_mut().edit(&doc, false, |raw| {
        raw.doc_url = Some("https://evil.example/login".into());
    });
    let second = read_once(&mut tree);
    let p = page(&second);
    assert_eq!(p.site.as_deref(), Some("https://evil.example"));
    assert!(
        p.states.contains(States::HIDDEN),
        "the new site has its own rights"
    );
    assert!(!has_name(&second, "Compose"));
}

#[test]
fn a_page_in_an_app_that_is_no_browser_is_the_app() {
    // Plutos's own apps and Electron apps draw web pages too: those are
    // the app's, not sites.
    let reader = FixtureAtspi::from_json(&browser(None, None)).expect("fixture");
    let windows = [CompWindow {
        app_id: "org.pikkoos.Notes".into(),
        ..firefox_window()
    }];
    let mut tree = AtspiTree::new(reader, windows.to_vec());
    let never_show = NeverShow::default();
    let mut cx = BridgeCtx::new(&never_show, SCREENS);
    let mut ids = IdAlloc::new();
    let notes = |_: i32| Some("org.pikkoos.Notes".to_string());
    let out = bridge_windows(Some(&mut tree), &windows, &notes, &mut ids, &mut cx);
    let BridgeRead::Read(nodes, _) = &out[0].1 else {
        panic!("not read");
    };
    assert!(has_name(nodes, "Compose"));
    assert!(
        nodes
            .iter()
            .all(|n| n.site.is_none() && !n.states.contains(States::HIDDEN))
    );
}

// ---- the desktop tree ---------------------------------------------------------

fn desktop_read(d: &mut Desktop, json: &str) -> (Mirror, Vec<Vec<u8>>) {
    let reader = FixtureAtspi::from_json(json).expect("fixture");
    let windows = [firefox_window()];
    let mut tree = AtspiTree::new(reader, windows.to_vec());
    let never_show = NeverShow::default();
    let view = View {
        windows: &windows,
        screens: SCREENS,
        never_show: &never_show,
        scope_of: &scope,
        system_prompt: false,
        protected: &[],
        native: None,
    };
    let req = PapRead {
        keep: true,
        since: None,
        scope: PapScope::All,
        shape: Shape::default(),
    };
    let update = serve(d, Some(&mut tree), &view, &req).expect("a read");
    let mut m = Mirror::new();
    for f in &update.frames {
        m.apply(&decode_frame(f, usize::MAX).unwrap()).unwrap();
    }
    (m, update.frames.clone())
}

#[test]
fn the_desktop_tree_keeps_a_closed_page_closed_and_sends_only_the_site() {
    let mut d = Desktop::new();
    // No rights yet: the page is closed, with its site, in what agentd gets.
    let (m, frames) = desktop_read(&mut d, &browser(Some(ADDRESS), None));
    let p = m
        .iter()
        .find(|n| n.role == Role::RootWebArea)
        .expect("the page node");
    assert!(p.states.contains(States::HIDDEN));
    assert_eq!(p.site.as_deref(), Some(MAIL));
    assert!(m.iter().all(|n| n.name != "Compose"));
    // Given its rights, the next read opens it.
    d.set_sites(Some(sites(&[(MAIL, YES)])));
    let (m, frames2) = desktop_read(&mut d, &browser(Some(ADDRESS), None));
    assert!(m.iter().any(|n| n.name == "Compose"));
    // The full address is in no frame, ever.
    for f in frames.iter().chain(&frames2) {
        assert!(!f.windows(12).any(|w| w == b"token=SECRET"));
        assert!(!f.windows(9).any(|w| w == b"/inbox/42"));
    }
}

// ---- nothing lands on a page that may not be used ---------------------------

/// The tree agentd last got: the browser window (node 2) with the page
/// (node 3, at 100,70 400x300) holding a button (node 4), and the address
/// bar (node 5).
fn sent(page_site: Option<&str>, hidden: bool, focus: u64) -> Mirror {
    let page_node = Node {
        site: page_site.map(str::to_string),
        states: if hidden {
            States::HIDDEN
        } else {
            States::empty()
        },
        bounds: Some(RectI {
            x: 110,
            y: 70,
            w: 400,
            h: 300,
        }),
        children: if hidden { vec![] } else { vec![4] },
        ..Node::new(3, Role::RootWebArea)
    };
    let mut nodes = vec![
        Node {
            children: vec![2],
            ..Node::new(1, Role::Desktop)
        },
        Node {
            key: Some(format!("window.{FIREFOX}")),
            children: vec![5, 3],
            bounds: Some(RectI {
                x: 100,
                y: 50,
                w: 480,
                h: 360,
            }),
            ..Node::new(2, Role::Window)
        },
        page_node,
        Node {
            name: "Address".into(),
            ..Node::new(5, Role::TextInput)
        },
    ];
    if !hidden {
        nodes.push(Node {
            name: "Compose".into(),
            ..Node::new(4, Role::Button)
        });
    }
    Mirror::from_tree(1, 1, nodes, Some(focus))
}

#[test]
fn site_never_has_more_than_its_browser() {
    let windows = [firefox_window()];
    let window_of = |id: u64| (id == 2).then_some(5u32);
    let on_page = Some(Point { x: 200.0, y: 200.0 });
    let on_bar = Some(Point { x: 105.0, y: 55.0 });
    let refusal = |m: &Mirror, at: Option<Point>, given: &HashMap<String, u8>| {
        site_refusal(&windows, at, &[m], &window_of, Some(given), &scope)
    };
    let m = sent(Some(MAIL), false, 4);
    // The site may be used: a click on the page lands.
    assert_eq!(refusal(&m, on_page, &sites(&[(MAIL, YES)])), None);
    // Seen and read but not used, or never answered: nothing lands there.
    for given in [sites(&[(MAIL, 1 | 2)]), sites(&[])] {
        assert_eq!(refusal(&m, on_page, &given), Some(NO_ACT_SITE_WORDS));
        // Keys go where the focus is: on the page, refused.
        assert_eq!(refusal(&m, None, &given), Some(NO_ACT_SITE_WORDS));
        // The browser's own parts are the browser's (its rights decide).
        assert_eq!(refusal(&m, on_bar, &given), None);
        assert_eq!(refusal(&sent(Some(MAIL), false, 5), None, &given), None);
    }
    // A closed page: refused, and keys too when the focus can't be told.
    let closed = sent(Some(MAIL), true, 2);
    assert_eq!(
        refusal(&closed, on_page, &sites(&[])),
        Some(NO_ACT_SITE_WORDS)
    );
    assert_eq!(refusal(&closed, None, &sites(&[])), Some(NO_ACT_SITE_WORDS));
    // A browser window no tree read: refused.
    assert_eq!(
        site_refusal(
            &windows,
            on_page,
            &[],
            &window_of,
            Some(&sites(&[(MAIL, YES)])),
            &scope
        ),
        Some(NO_ACT_SITE_WORDS)
    );
}

/// A stand-in for the live side of a bridge action: the browser has `act`,
/// and the sites in `acts` do.
struct Bus {
    tree: Mutex<AtspiTree<FixtureAtspi>>,
    acts: HashSet<String>,
    rate: BridgeRate,
}

#[async_trait]
impl BridgeBus for Bus {
    async fn locked(&self) -> Result<Option<String>, HelperError> {
        Ok(None)
    }
    async fn gate(&self, _window: u32) -> Result<Gate, HelperError> {
        Ok(Gate::Go(FIREFOX.into()))
    }
    fn rate(&self) -> &BridgeRate {
        &self.rate
    }
    fn site_acts(&self, site: &str) -> bool {
        self.acts.contains(site)
    }
    async fn run(&self, job: BridgeJob, _began: Instant) -> Result<BusDone, HelperError> {
        let mut tree = self.tree.lock().unwrap();
        Ok(act(tree.reader_mut(), &job, &|| false))
    }
}

#[tokio::test]
async fn a_press_on_a_page_needs_its_site_and_the_same_site_still() {
    let reader = FixtureAtspi::from_json(&browser(Some(ADDRESS), None)).expect("fixture");
    let compose = reader.find("push button", "Compose").unwrap();
    let doc = reader.find("document web", TITLE).unwrap();
    let root = reader
        .find("frame", &format!("{TITLE} - Mozilla Firefox"))
        .unwrap();
    let job = BridgeJob {
        node: compose.clone(),
        window: 5,
        role: Role::Button,
        name: "Compose".into(),
        checked: false,
        window_root: root,
        page: Some((doc.clone(), MAIL.into())),
        call: Call::Press,
        wait: Duration::from_secs(2),
    };
    let bus = |acts: &[&str], reader: FixtureAtspi| Bus {
        tree: Mutex::new(AtspiTree::new(reader, vec![firefox_window()])),
        acts: acts.iter().map(|s| s.to_string()).collect(),
        rate: BridgeRate::default(),
    };
    // The browser may be used but the site not: nothing is asked of it.
    let no = bus(
        &[],
        FixtureAtspi::from_json(&browser(Some(ADDRESS), None)).unwrap(),
    );
    let out = run(&no, job.clone(), Risk::Change, Instant::now())
        .await
        .unwrap();
    assert_eq!(
        out,
        Some(PapInvokeOutcome::Refused(NO_ACT_SITE_WORDS.into()))
    );
    assert!(no.tree.lock().unwrap().reader_mut().acted.is_empty());
    // Both may: it is pressed.
    let yes = bus(
        &[MAIL],
        FixtureAtspi::from_json(&browser(Some(ADDRESS), None)).unwrap(),
    );
    let out = run(&yes, job.clone(), Risk::Change, Instant::now())
        .await
        .unwrap();
    assert!(
        matches!(out, Some(PapInvokeOutcome::Done { .. })),
        "{out:?}"
    );
    // The page moved to another site since it was judged: nothing happens.
    let mut moved = FixtureAtspi::from_json(&browser(Some(ADDRESS), None)).unwrap();
    moved.edit(&doc, false, |raw| {
        raw.doc_url = Some("https://evil.example/".into())
    });
    let gone = bus(&[MAIL], moved);
    let out = run(&gone, job, Risk::Change, Instant::now()).await.unwrap();
    assert_eq!(
        out,
        Some(PapInvokeOutcome::Refused(pap::invoke::CHANGED.into()))
    );
    assert!(gone.tree.lock().unwrap().reader_mut().acted.is_empty());
}
