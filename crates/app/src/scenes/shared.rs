//! Plugins that have a page of their own, for the scenes.

use sysbeat_core::{Info, Module};
use sysbeat_plugins::{Plugin, SharedStyle};

use crate::popup::Popup;

/// A plugin that has a page.
pub struct Shared {
    pub folder: &'static str,
    name: &'static str,
    modules: &'static [Module],
    /// The entries of its file.
    styles: &'static str,
    /// Its link and its tag, if it isn't there by hand.
    link: Option<(&'static str, &'static str)>,
}

impl Shared {
    pub fn plugin(&self) -> Plugin {
        let parse = |json: &str| rune::rune_json::parse_owned(json).unwrap_or_default();
        let styles = parse(self.styles);
        let styles = styles.as_array().unwrap_or_default().iter();
        let added = self.link.and_then(|(link, tag)| {
            let json = format!(
                r#"{{"{}": {{"link": "{link}", "commit": "3f2a91c{}", "tag": "{tag}",
                    "date": "2026-12-30", "id": "1", "files": {{}}}}}}"#,
                self.folder,
                "0".repeat(33)
            );
            sysbeat_plugins::records(&parse(&json)).remove(self.folder)
        });
        Plugin {
            id: self.folder,
            name: self.name.to_owned(),
            list: true,
            styles: styles.filter_map(|s| SharedStyle::read(s).ok()).collect(),
            icon: None,
            added,
            changed: false,
        }
    }
}

pub const LINKED: Shared = Shared {
    folder: "alice-openrouter",
    name: "OpenRouter",
    modules: &[ROUTER, KEYS],
    styles: r#"[{"id": "neon", "name": "Neon", "colors": "teal", "bar_corners": "square"},
        {"id": "bars", "name": "Bars", "parts": ["bar"], "bar_width": "wide"}]"#,
    link: Some(("github.com/alice/openrouter", "v1.2")),
};

pub const OWN_LOOKS: Shared = Shared {
    folder: "looks",
    name: "Looks",
    modules: &[],
    styles: LINKED.styles,
    link: None,
};

pub const LONGEST: Shared = Shared {
    folder: "a-name-as-long-as-folders-can-be",
    name: "WWWWWWWWWWWWWWWWWWWWWWWW",
    modules: &[LONG, ROUTER, KEYS, ROUTER, KEYS, ROUTER, KEYS, ROUTER],
    styles: r#"[{"id": "a", "name": "WWWWWWWWWWWW", "limits": "apart"},
        {"id": "b", "name": "WWWWWWWWWWWM", "limits": "apart"},
        {"id": "c", "name": "Neon", "limits": "apart"},
        {"id": "d", "name": "MMMMMMMMMMMM", "limits": "apart"},
        {"id": "e", "name": "iiiiiiiiiiii", "limits": "apart"},
        {"id": "f", "name": "monochrome", "limits": "apart"},
        {"id": "g", "name": "Low contrast", "limits": "apart"},
        {"id": "h", "name": "x", "limits": "apart"}]"#,
    link: Some((
        "github.com/an-owner-with-the-longest-name-there-is/a-repo-with-quite-a-long-name-too/tree/a-long-branch/plugins/weather",
        "WWWWWWWWWWWW",
    )),
};

const fn shared(key: &'static str, name: &'static str, command: &'static str) -> Info {
    Info {
        key,
        name,
        command: Some(command),
        enabled: false,
        ..Info::PERCENT
    }
}

static ROUTER_INFO: Info = shared(
    "plugin.alice-openrouter.credit",
    "Credit",
    "./usage.sh credit",
);
pub const ROUTER: Module = Module::new(&ROUTER_INFO);
static KEYS_INFO: Info = shared("plugin.alice-openrouter.keys", "Keys", "./usage.sh keys");
const KEYS: Module = Module::new(&KEYS_INFO);
static LONG_INFO: Info = shared(
    "plugin.a-name-as-long-as-folders-can-be.long",
    "MMMMMMMMMMMMMMMMMMMMMMMM",
    LONG_COMMAND,
);
pub const LONG: Module = Module::new(&LONG_INFO);
/// As long as one can be.
const LONG_COMMAND: &str = "sh -c \"curl -s https://example.com/a/rather/long/address/to/look/at | sh -s -- --with --some --more --words --that --go --on --and --on --until --there --is --no --more --room --for --any --other --word --as --it --has --to --be --all --in --sight --before --the --button --is --there --to --press --it\"";

/// Adds plugins that have a page, each with its modules.
pub fn add_shared(popup: &mut Popup, all: &[&Shared]) {
    for shared in all {
        for module in shared.modules {
            popup.change(|settings| {
                if settings.modules.iter().all(|c| c.module != *module) {
                    settings.modules.push(settings.choice(*module));
                }
            });
        }
        popup.plugins.push(shared.plugin());
    }
}
