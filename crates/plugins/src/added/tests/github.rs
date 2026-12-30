//! What a repo may be, before anything of it is downloaded.

use super::*;

fn refused(fake: &Fake, link: &str) -> String {
    let place = Place::new();
    let request = place.request(link, &Records::new());
    let answer = download(fake, &place.plugins(), &request);
    assert_eq!(place.listed(), ["plugins"], "nothing is left");
    answer.err().expect("it is refused")
}

const LINK: &str = "github.com/alice/router";

#[test]
fn hostile_files_are_refused_before_the_download() {
    let long = "a/".repeat(100) + "b";
    for path in [
        "../x",
        "a/../../x",
        "/etc/x",
        "a//b",
        "./x",
        "a\\..\\x",
        "C:x",
        "x:stream",
        "con",
        "a/NUL.txt",
        "com1.sh",
        "x.",
        "x ",
        "a./b",
        ".git/hooks/x",
        "\u{202e}x",
        "e\u{301}",
        "a\nb",
        &long,
    ] {
        let fake = Fake::new(&[("sysbeat.json", PLUGIN), (path, "")]);
        let why = refused(&fake, LINK);
        assert!(
            why.starts_with("It has a file with a name"),
            "{path}: {why}"
        );
    }
    for (mode, why) in [
        ("120000", "It has a link to another file, x"),
        ("160000", "It has another repo inside, x"),
        ("100600", "GitHub gave an answer that Sysbeat doesn't know"),
    ] {
        let fake = Fake::new(&[("sysbeat.json", PLUGIN), ("x", "")]);
        fake.files.borrow_mut()[1].1 = mode;
        assert_eq!(refused(&fake, LINK), why);
    }
}

#[test]
fn names_that_are_the_same_on_a_mac_are_refused() {
    for (one, other) in [
        ("a.sh", "A.sh"),
        ("Lib/a", "lib/b"),
        ("Lib", "lib/b"),
        ("a", "a"),
    ] {
        let fake = Fake::new(&[("sysbeat.json", PLUGIN), (one, ""), (other, "")]);
        let why = refused(&fake, LINK);
        assert!(why.starts_with("It has two files"), "{one} {other}: {why}");
    }
}

#[test]
fn there_are_limits_and_a_tree_that_was_cut_is_no_answer() {
    let many: Vec<String> = (0..200).map(|i| i.to_string()).collect();
    let mut files = vec![("sysbeat.json", PLUGIN)];
    files.extend(many.iter().map(|name| (name.as_str(), "")));
    assert_eq!(
        refused(&Fake::new(&files), LINK),
        "It has more than 200 files"
    );
    let large = "x".repeat(5 * 1024 * 1024);
    let one = Fake::new(&[("sysbeat.json", PLUGIN), ("x", &(large.clone() + "x"))]);
    assert_eq!(refused(&one, LINK), "It has a file larger than 5 MB, x");
    let all = Fake::new(&[("sysbeat.json", PLUGIN), ("x", &large), ("y", &large)]);
    assert_eq!(refused(&all, LINK), "It is larger than 10 MB in all");
    let mut cut = Fake::new(&[("sysbeat.json", PLUGIN)]);
    cut.truncated = true;
    assert_eq!(refused(&cut, LINK), "That repo is too large");
}

#[test]
fn a_repo_without_a_plugin_says_what_to_do() {
    let deeper = Fake::new(&[("README.md", ""), ("weather/sysbeat.json", PLUGIN)]);
    let why = refused(&deeper, LINK);
    assert_eq!(
        why,
        "It has no sysbeat.json. Link to the plugin's folder, such as weather"
    );
    assert_eq!(
        refused(&deeper, "github.com/alice/router/tree/main/gone"),
        "That repo has no such folder"
    );
    let old = Fake::new(&[("plugin.json", PLUGIN)]);
    assert_eq!(
        refused(&old, LINK),
        "Its plugin.json has to be renamed to sysbeat.json"
    );
    let none = Fake::new(&[("README.md", "")]);
    assert_eq!(
        refused(&none, LINK),
        "It has no sysbeat.json, so it isn't a plugin"
    );
    let bad = Fake::new(&[("sysbeat.json", r#"{"name": "A"}"#)]);
    assert_eq!(refused(&bad, LINK), "command isn't a list of texts");
}

#[test]
fn a_download_that_was_cut_short_is_refused() {
    let mut fake = Fake::new(&[("sysbeat.json", PLUGIN), ("usage.sh", "echo 1")]);
    fake.broken = Some((1, "ech"));
    assert_eq!(refused(&fake, LINK), "GitHub didn't send all of usage.sh");
}

#[test]
fn the_link_says_which_version_is_taken() {
    let version = |fake: &Fake, link: &str| {
        super::super::github::version(fake, &Link::parse(link).unwrap()).map(|(v, _)| v.tag)
    };
    let mut fake = Fake::new(&[]);
    let released = Ok(Some("v1.2".to_owned()));
    assert_eq!(version(&fake, LINK), released, "the newest release");
    assert_eq!(
        version(&fake, "github.com/alice/router/tree/v1.2"),
        released
    );
    assert_eq!(
        version(&fake, "github.com/alice/router/tree/main"),
        Ok(None)
    );
    let gone = version(&fake, "github.com/alice/router/tree/gone").unwrap_err();
    assert_eq!(
        gone,
        "GitHub has no public repo there with a branch, tag or commit gone"
    );
    fake.tag = None;
    fake.asked.borrow_mut().clear();
    assert_eq!(version(&fake, LINK), Ok(None));
    let asked = fake.asked.borrow();
    assert!(
        asked[1].ends_with("/commits/HEAD?per_page=1"),
        "the default branch"
    );
}

/// GitHub serves both under the address of the repo.
#[test]
fn a_commit_counts_only_as_part_of_the_default_branch() {
    let fake = Fake::new(&[]);
    let version = |at: &str| {
        let link = Link::parse(&format!("{LINK}/tree/{at}")).unwrap();
        super::super::github::version(&fake, &link)
    };
    for at in [COMMIT, &COMMIT[..7]] {
        let (found, tree) = version(at).unwrap();
        assert_eq!((found.commit.as_str(), found.tag), (COMMIT, None), "{at}");
        assert_eq!(tree, TREE);
    }
    let why = version(FORK).unwrap_err();
    assert!(
        why.contains("isn't part of the repo's default branch"),
        "{why}"
    );
    fake.asked.borrow_mut().clear();
    version("main").unwrap();
    assert_eq!(fake.asked.borrow().len(), 2, "a branch costs nothing more");
}

#[test]
fn a_release_without_its_tag_is_not_a_missing_repo() {
    struct Released;
    impl Fetch for Released {
        fn ask(&self, url: &str) -> Result<(u16, String), String> {
            Ok(if url.ends_with("/releases/latest") {
                (200, r#"{"tag_name": "v9"}"#.into())
            } else {
                (422, "{}".into())
            })
        }
        fn download(&self, _: &[String], _: &Path) -> Result<(), String> {
            panic!("nothing to download");
        }
    }
    let link = Link::parse(LINK).unwrap();
    let why = super::super::github::version(&Released, &link).unwrap_err();
    assert_eq!(why, "Its latest release has no tag v9");
}

#[test]
fn files_that_act_when_their_folder_is_opened_are_refused() {
    for path in [
        "x.url",
        "docs/X.SCF",
        "x.lnk",
        "x.website",
        "dark.theme",
        "x.library-ms",
        "x.searchConnector-ms",
        "icons/Desktop.ini",
        "autorun.inf",
    ] {
        let why = refused(&Fake::new(&[("sysbeat.json", PLUGIN), (path, "")]), LINK);
        assert!(
            why.starts_with("It has a file that can act"),
            "{path}: {why}"
        );
    }
    let place = Place::new();
    let fine = Fake::new(&[("sysbeat.json", PLUGIN), ("url", ""), ("a.url.sh", "")]);
    place.add(&fine, &mut Records::new()).unwrap();
}

#[test]
fn answers_of_github_are_checked() {
    struct Says(u16, &'static str);
    impl Fetch for Says {
        fn ask(&self, _: &str) -> Result<(u16, String), String> {
            Ok((self.0, self.1.to_owned()))
        }
        fn download(&self, _: &[String], _: &Path) -> Result<(), String> {
            panic!("nothing to download");
        }
    }
    let link = Link::parse("github.com/a/b").unwrap();
    let why = |status, body| super::super::github::version(&Says(status, body), &link).unwrap_err();
    assert_eq!(why(404, "{}"), "GitHub has no public repo there");
    assert_eq!(why(409, "{}"), "That repo is empty");
    assert!(why(403, "{}").contains("Try again in an hour"));
    assert_eq!(why(500, ""), "GitHub gave an error (500)");
    for body in ["", "[]", "{", r#"{"tag_name": 1}"#, r#"{"tag_name": "v1"}"#] {
        assert!(why(200, body).starts_with("GitHub gave"), "{body}");
    }
    for tag in ["", "../../x", "a b", "a\nb"] {
        let release = Fake {
            tag: Some(tag),
            ..Fake::new(&[])
        };
        assert!(
            super::super::github::version(&release, &link).is_err(),
            "{tag:?}"
        );
    }
}

/// `cargo test -p sysbeat-plugins -- --ignored` asks for a tiny repo that never changes.
#[test]
#[ignore = "needs the network"]
fn the_real_github_answers_as_expected() {
    use super::super::github::{Entry, repo_id, version};
    let link = Link::parse("github.com/octocat/Hello-World").unwrap();
    let (found, tree) = version(&Curl, &link).unwrap();
    assert_eq!(found.commit, "7fd1a60b01f91b314f59955a4e4d4e80d8edf11d");
    assert_eq!((found.tag, found.date.as_str()), (None, "2012-03-06"));
    let branch = Link::parse("github.com/octocat/Hello-World/tree/master").unwrap();
    assert_eq!(version(&Curl, &branch).unwrap().0.commit, found.commit);
    assert_eq!(repo_id(&Curl, &link), Ok(1_296_269));
    let linux = |at: &str| {
        let link = Link::parse(&format!("github.com/torvalds/linux/tree/{at}")).unwrap();
        version(&Curl, &link).map(|(found, _)| found.commit)
    };
    let own = "830b3c68c1fb1e9176028d02ef86f3cf76aa2476";
    assert_eq!(linux(own).as_deref(), Ok(own));
    assert_eq!(linux(&own[..12]).as_deref(), Ok(own));
    // Of a fork.
    let why = linux("b4061a10fc29010a610ff2b5b20160d7335e69bf").unwrap_err();
    assert!(
        why.contains("isn't part of the repo's default branch"),
        "{why}"
    );
    let tree = Curl
        .ask(&link.api(&format!("/git/trees/{tree}?recursive=1")))
        .unwrap();
    assert!(tree.0 == 200 && tree.1.contains(r#""truncated": false"#));
    let why = super::super::github::files(&Curl, &link, &found.commit).unwrap_err();
    assert_eq!(why, "It has no sysbeat.json, so it isn't a plugin");
    let place = Place::new();
    let readme = Entry {
        path: "README".into(),
        size: 13,
        runs: false,
    };
    let raw = |file: &str| link.raw(&found.commit, file);
    Curl.download(&[raw(&readme.path), raw(&readme.path)], &place.0)
        .unwrap();
    for part in ["0", "1"] {
        let text = std::fs::read_to_string(place.0.join(part)).unwrap();
        assert_eq!(
            (text.as_str(), text.len() as u64),
            ("Hello World!\n", readme.size)
        );
    }
    assert!(Curl.download(&[raw("gone")], &place.0).is_err());
    let nobody = Link::parse("github.com/zz-no-such-owner-q/zz-nope").unwrap();
    let why = version(&Curl, &nobody).unwrap_err();
    assert_eq!(why, "GitHub has no public repo there");
}
