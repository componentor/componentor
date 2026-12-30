//! The documentation for people who make plugins, followed word for word: `docs/plugins/first-plugin.md` alone gives a plugin
//! that works in a site (record 0018, step 7).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use app::contact::VERSION;
use app::plugins::change::Wish;
use app::plugins::store;
use componentor_accounts::testing::copies::with_two_copies;
use componentor_plugin_kit::new::{self, New};
use componentor_plugin_kit::source;
use componentor_plugin_package::{Manifest, Package};
use componentor_releases::making::SecretKey;
use laravel::testing::prelude::*;
use serde_json::json;

use super::plugins::{World, change};
use super::support::*;

const FIRST: &str = include_str!("../../../../docs/plugins/first-plugin.md");
const REFERENCE: &str = include_str!("../../../../docs/plugins/plugin-json.md");
const SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// What stands between three marks and the next three, with what stands behind the first ones.
fn blocks(text: &str) -> Vec<(&str, &str)> {
    let mut parts = text.split("\n```").skip(1);
    let mut found = Vec::new();
    while let Some(block) = parts.next() {
        found.push(block.split_once('\n').unwrap());
        parts.next();
    }
    found
}

/// Somebody who does what the page says, and nothing else.
struct Reader {
    place: PathBuf,
    folder: PathBuf,
    key: SecretKey,
    packed: Vec<Package>,
    tested: u32,
}

impl Reader {
    fn follow(&mut self, says: &str, text: &str) {
        let words: Vec<_> = says.split(' ').collect();
        match words[..] {
            ["sh"] => text.lines().for_each(|line| self.run(line)),
            [_, "src/lib.rs", place] => self.change_code(place, text),
            [_, file] => {
                let file = self.folder.join(file);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, text).unwrap();
            }
            _ => panic!("nobody knows what to do with {says}"),
        }
    }

    fn run(&mut self, line: &str) {
        let words: Vec<_> = line.split(' ').collect();
        match words[..] {
            ["rustup", "update", "stable"] => {}
            // It's the one of this repository.
            ["cargo", "install", .., package] => assert_eq!(package, "componentor-plugin-kit"),
            ["componentor-plugin", "new", slug] => {
                let new = New {
                    slug,
                    name: None,
                    author: "Ann Berg",
                    sdk: Some(&Path::new(SOURCE).join("crates/plugin-sdk")),
                };
                let folder = new::write(&self.place, &new).unwrap();
                // The same versions as here, so that nothing is downloaded. And what is built once isn't built again.
                fs::copy(Path::new(SOURCE).join("Cargo.lock"), folder.join("Cargo.lock")).unwrap();
                let target = json!(Path::new(env!("CARGO_TARGET_TMPDIR")).join("plugins"));
                let config = format!("[build]\ntarget-dir = {target}\n[net]\noffline = true\n");
                fs::create_dir(folder.join(".cargo")).unwrap();
                fs::write(folder.join(".cargo/config.toml"), config).unwrap();
            }
            ["cd", folder] => self.folder = self.place.join(folder),
            ["rm", "-r", folder] => fs::remove_dir_all(self.folder.join(folder)).unwrap(),
            ["cargo", "test"] => {
                let mut cargo = Command::new(env!("CARGO"));
                let output = cargo.arg("test").current_dir(&self.folder).output().unwrap();
                let said = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
                let is_fine = output.status.success() && said.contains("... ok") && !said.contains("warning");
                assert!(is_fine, "{said}");
                self.tested += 1;
            }
            ["componentor-plugin", "pack"] => {
                let (_, package) = source::pack(&self.folder, None, &self.key).unwrap();
                self.packed.push(package);
            }
            _ => panic!("nobody knows what `{line}` does"),
        }
    }

    /// The small changes, each as the text before it says.
    fn change_code(&self, place: &str, text: &str) {
        let file = self.folder.join("src/lib.rs");
        let code = fs::read_to_string(&file).unwrap();
        let code = match place {
            "hello" => {
                let code = code.replace("\"hello\" => hello,", "\"list\" => list,");
                let (before, rest) = code.split_once("fn hello(").unwrap();
                let (_, after) = rest.split_once("\n}\n").unwrap();
                format!("{before}{text}\n{after}")
            }
            "top" => format!("{text}\n{code}"),
            "tests" => format!("{}\n{text}\n}}\n", code.trim_end().strip_suffix('}').unwrap()),
            _ => panic!("where is {place}?"),
        };
        fs::write(file, code).unwrap();
    }
}

#[laravel::test]
async fn a_first_plugin_comes_from_the_page_alone(_app: Application) -> laravel::Result<()> {
    let place = tempfile::tempdir().unwrap();
    let mut reader = Reader {
        folder: place.path().to_owned(),
        place: place.path().to_owned(),
        key: SecretKey::make("ann"),
        packed: Vec::new(),
        tested: 0,
    };
    for (says, text) in blocks(FIRST) {
        reader.follow(says, text);
    }
    assert_eq!((reader.packed.len(), reader.tested), (3, 2));
    let packed = reader.packed;
    // In a database of its own, because MySQL can't undo that a table was made.
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |app, _| {
        app.scope(async || {
            let world = World::new();
            app.swap(world.plugins("one"));
            it_works(app, &packed).await;
        })
        .await;
    })
    .await
}

async fn it_works(app: &Application, packed: &[Package]) {
    let mut ann = ann(app).await;
    let page = |element: &str| {
        let element = json!({ "type": format!("fresh-today/{element}"), "props": { "title": "Today" } });
        json!({ "root": [{ "type": "core/section", "slots": { "default": [element] } }] })
    };
    for (at, package) in packed.iter().enumerate() {
        let version = store::take_in(package).await.unwrap();
        // Only the first one is from somebody new.
        let trusts_key = at == 0;
        change(app, Wish::Install { version, trusts_key }).await.unwrap();
        if at == 0 {
            let mut hello = page("hello");
            hello["root"][0]["slots"]["default"][0]["props"] = json!({ "name": "Bo" });
            let entry = json!({ "title": "Hi", "content": hello });
            let entry = ann.api("/content/page", entry).await;
            ann.act(&entry, "publish").await;
            app.get("/hi").await.assert_ok().assert_see("Hello, Bo!");
        }
    }
    const THINGS: &str = "/dashboard/plugins/fresh-today/pages/things";
    let entry = json!({ "title": "Our bread", "content": page("list") });
    let entry = ann.api("/content/page", entry).await;
    ann.act(&entry, "publish").await;
    app.get("/our-bread")
        .await
        .assert_ok()
        .assert_see("Today")
        .assert_see("Nothing yet today.");
    let wrong = ann.post(THINGS, &[("action", "add"), ("do-name", " ")]).await;
    wrong.assert_see("Write what it is");
    let form = [("action", "add"), ("do-name", "Rye <b>"), ("do-price", "5")];
    let done = ann.post(THINGS, &form).await;
    let shown = ann.follow(&done).await;
    shown.assert_see("Rye &lt;b&gt; is on the list.").assert_see("Delete");
    app.get("/our-bread")
        .await
        .assert_see("<span>Rye &lt;b&gt;</span><span>5</span>")
        .assert_dont_see("Nothing yet today.");
    let html = shown.text();
    let (_, row) = html.split_once("name=\"row\" value=\"").unwrap();
    let row = row.split('"').next().unwrap();
    ann.post(THINGS, &[("action", "delete"), ("row", row)]).await;
    app.get("/our-bread").await.assert_see("Nothing yet today.");
}

#[test]
fn every_plugin_json_in_the_documentation_is_right() {
    let mut read = 0;
    for (says, text) in [blocks(FIRST), blocks(REFERENCE)].concat() {
        if says == "json plugin.json" {
            Manifest::read(text.as_bytes(), VERSION.parse().unwrap()).unwrap_or_else(|why| panic!("{why}: {text}"));
            read += 1;
        }
    }
    assert!(read >= 3, "{read}");
}
