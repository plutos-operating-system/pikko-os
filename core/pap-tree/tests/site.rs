//! Sites (Task 44a): the exact origin a browser reports for a page.

use pap_tree::Site;

fn site(url: &str) -> Option<String> {
    Site::from_url(url).map(|s| s.as_str().to_string())
}

#[test]
fn site_is_exact_origin() {
    // The path, query, fragment and sign-in are not part of it.
    assert_eq!(
        site("https://mail.example.com/inbox/42?q=x#top").as_deref(),
        Some("https://mail.example.com")
    );
    assert_eq!(
        site("https://someone:secret@mail.example.com/").as_deref(),
        Some("https://mail.example.com")
    );
    // Capitals don't make another site.
    assert_eq!(
        site("HTTPS://Mail.Example.COM").as_deref(),
        Some("https://mail.example.com")
    );
    // A subdomain, a parent domain and a port are each a site of their own.
    let mail = Site::from_url("https://mail.example.com/").unwrap();
    for other in [
        "https://example.com/",
        "https://evil.mail.example.com/",
        "https://mail.example.com:8443/",
        "https://mail.example.com.evil.net/",
    ] {
        assert_ne!(Site::from_url(other).as_ref(), Some(&mail), "{other}");
    }
    assert_eq!(mail.host(), "mail.example.com");
    assert_eq!(
        Site::from_url("http://localhost:8080/app").unwrap().host(),
        "localhost:8080"
    );
    // Written in its one form, it reads back as itself.
    assert_eq!(Site::parse(mail.as_str()), Some(mail));
}

#[test]
fn http_data_blob_and_opaque_have_no_site() {
    for url in [
        "http://example.com/",
        "data:text/html,<b>hi</b>",
        "blob:https://mail.example.com/6c1f4e9a",
        "file:///home/me/page.html",
        "about:blank",
        "about:preferences",
        "moz-extension://abc/page.html",
        "chrome://settings",
        "javascript:alert(1)",
        "null",
        "",
        "https://",
        "https:///path",
        "https://exa mple.com/",
        "https://exa%6dple.com/",
        "https://[::1]/",
        "https:mail.example.com",
    ] {
        assert_eq!(site(url), None, "{url}");
    }
    // Plain http only for a developer's own computer.
    assert_eq!(
        site("http://localhost:3000/").as_deref(),
        Some("http://localhost:3000")
    );
    assert_eq!(
        site("https://localhost/").as_deref(),
        Some("https://localhost")
    );
    assert_eq!(
        site("http://app.localhost/").as_deref(),
        Some("http://app.localhost")
    );
    assert_eq!(site("http://localhost.example.com/"), None);
}

#[test]
fn mixed_alphabet_host_is_shown_as_ascii() {
    // "аpple.com" with a Cyrillic "а": never shown as "apple.com".
    let s = Site::from_url("https://\u{430}pple.com/login").unwrap();
    assert_eq!(s.as_str(), "https://xn--pple-43d.com");
    assert_eq!(s.host(), "xn--pple-43d.com");
    assert!(s.as_str().is_ascii());
    // The same site whether the browser sends it in letters or as ASCII.
    assert_eq!(
        Site::from_url("https://b\u{fc}cher.de/"),
        Site::from_url("https://xn--bcher-kva.de/")
    );
    assert_eq!(
        site("https://\u{43f}\u{440}\u{438}\u{43c}\u{435}\u{440}.example/").as_deref(),
        Some("https://xn--e1afmkfd.example")
    );
    // Letters that aren't letters (a slash look-alike) make no site.
    assert_eq!(site("https://mail\u{2215}example.com/"), None);
}

#[test]
fn a_page_site_travels_in_snapshots_and_diffs() {
    use pap_schema::{Body, StringTable, decode_frame, encode_frame};
    use pap_tree::{Mirror, Node, Role, diff};
    let frame = |seq: u64, base: u64, body: Body| {
        decode_frame(&encode_frame(seq, base, &body), 1 << 20).unwrap()
    };
    let tree = |seq: u64, site: Option<&str>| {
        Mirror::from_tree(
            seq,
            1,
            vec![
                Node {
                    children: vec![2],
                    ..Node::new(1, Role::Window)
                },
                Node {
                    name: "Inbox".into(),
                    site: site.map(str::to_string),
                    ..Node::new(2, Role::RootWebArea)
                },
            ],
            None,
        )
    };
    let first = tree(1, Some("https://mail.example.com"));
    let mut strings = StringTable::default();
    let mut reader = Mirror::new();
    for part in first.to_snapshot(&mut strings) {
        reader.apply(&frame(1, 0, part)).unwrap();
    }
    assert_eq!(
        reader.node(2).unwrap().site.as_deref(),
        Some("https://mail.example.com")
    );
    // Moving to another site, then to none: each a diff of the site alone.
    for (seq, site) in [(2, Some("https://example.org")), (3, None)] {
        let next = tree(seq, site);
        let d = diff(
            &tree(seq - 1, reader.node(2).unwrap().site.as_deref()),
            &next,
            &mut strings,
        );
        assert_eq!(d.upserts.len(), 1);
        assert!(d.upserts[0].site_ref.is_some() && d.upserts[0].name_ref.is_none());
        reader.apply(&frame(seq, seq - 1, Body::Diff(d))).unwrap();
        assert_eq!(reader.node(2).unwrap().site.as_deref(), site);
    }
}
