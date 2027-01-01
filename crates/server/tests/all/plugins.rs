//! Plugins on a site (record 0018): from one set to the next while visitors ask, several copies, what each may read, and
//! what is kept. What plugins can do to the computer is tested in `crates/plugin-host`, and the page in `plugin_page.rs`.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use app::contact::VERSION;
use app::plugins::change::{Done, No, Wish, clean_up};
use app::plugins::set::Set;
use app::plugins::{self, Pace, Plugins, Programs, store};
use async_trait::async_trait;
use componentor_accounts::audit::{Action, By};
use componentor_accounts::testing::copies::with_two_copies;
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_host::{COMPILE, Failed, Host, Launch, OTHER_VERSION, RUN, Settings, Site};
use componentor_plugin_package::Package;
use componentor_plugin_package::making::package;
use componentor_releases::making::SecretKey;
use laravel::db::{self, col};
use laravel::foundation::ApplicationBuilder;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::process::Child;
use wasm_encoder::{
    CodeSection, ConstExpr, DataSection, ExportKind, ExportSection, Function, FunctionSection, MemorySection,
    MemoryType, Module, TypeSection, ValType,
};

use super::support::*;

const PROGRAM: &str = env!("CARGO_BIN_EXE_componentor-server");

/// The smallest plugin: it answers every call with the same.
pub fn code(answer: &str) -> Vec<u8> {
    let answer = json!({ "ok": answer }).to_string().into_bytes();
    let mut types = TypeSection::new();
    types.ty().function([ValType::I32], [ValType::I32]);
    types.ty().function([ValType::I32, ValType::I32], [ValType::I64]);
    let mut functions = FunctionSection::new();
    functions.function(0).function(1);
    let mut memories = MemorySection::new();
    memories.memory(MemoryType {
        minimum: 1,
        maximum: None,
        memory64: false,
        shared: false,
        page_size_log2: None,
    });
    let mut exports = ExportSection::new();
    exports
        .export("memory", ExportKind::Memory, 0)
        .export("reserve", ExportKind::Func, 0)
        .export("call", ExportKind::Func, 1);
    let mut code = CodeSection::new();
    let mut reserve = Function::new([]);
    reserve.instructions().i32_const(1024).end();
    let mut call = Function::new([]);
    // The answer begins at 0.
    call.instructions().i64_const(answer.len().try_into().unwrap()).end();
    code.function(&reserve).function(&call);
    let mut data = DataSection::new();
    data.active(0, &ConstExpr::i32_const(0), answer.iter().copied());
    let mut module = Module::new();
    module.section(&types).section(&functions).section(&memories);
    module.section(&exports).section(&code).section(&data);
    module.finish()
}

/// A plugin of this repository, built from its source.
fn built(package: &str) -> Vec<u8> {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("plugins");
    let mut cargo = Command::new(env!("CARGO"));
    cargo
        .args(["build", "--locked", "--release", "--package", package])
        .args(["--target", "wasm32-unknown-unknown", "--target-dir"])
        .arg(&folder)
        .current_dir(env!("CARGO_MANIFEST_DIR"));
    // Flags for this computer are wrong for WebAssembly.
    for (name, _) in std::env::vars_os() {
        let text = name.to_string_lossy();
        if text.contains("RUSTFLAGS") || text.contains("WRAPPER") || text.contains("LLVM") {
            cargo.env_remove(&name);
        }
    }
    let built = cargo.output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let file = format!("wasm32-unknown-unknown/release/{}.wasm", package.replace('-', "_"));
    std::fs::read(folder.join(file)).unwrap()
}

/// The plugin that the tests of the plugin host have. It can ask the site, and fail.
pub fn asking() -> &'static [u8] {
    static CODE: OnceLock<Vec<u8>> = OnceLock::new();
    CODE.get_or_init(|| built("componentor-test-plugin"))
}

/// The plugin that sends emails.
pub fn email() -> &'static [u8] {
    static CODE: OnceLock<Vec<u8>> = OnceLock::new();
    CODE.get_or_init(|| built("componentor-email-plugin"))
}

/// The plugin with forms.
pub fn forms() -> &'static [u8] {
    static CODE: OnceLock<Vec<u8>> = OnceLock::new();
    CODE.get_or_init(|| built("componentor-forms-plugin"))
}

/// The plugin with products.
pub fn shop() -> &'static [u8] {
    static CODE: OnceLock<Vec<u8>> = OnceLock::new();
    CODE.get_or_init(|| built("componentor-shop-plugin"))
}

/// The plugin that pays at a provider, in test mode.
pub fn stripe() -> &'static [u8] {
    static CODE: OnceLock<Vec<u8>> = OnceLock::new();
    CODE.get_or_init(|| built("componentor-stripe-plugin"))
}

/// Counts the programs that are started.
#[derive(Debug, Default)]
pub struct Counting {
    pub started: AtomicU32,
}

#[async_trait]
impl Launch for Counting {
    async fn launch(&self, command: tokio::process::Command) -> std::io::Result<Child> {
        self.started.fetch_add(1, Ordering::SeqCst);
        let programs = Programs {
            instead: Some(PathBuf::from(PROGRAM)),
        };
        programs.launch(command).await
    }
}

/// A folder, and how plugins are started.
pub struct World {
    pub folder: TempDir,
    pub launch: Arc<Counting>,
}

/// What a test plugin says about itself.
pub fn manifest(slug: &str, version: &str, permissions: &[&str]) -> Value {
    json!({
        "format": 1, "slug": slug, "name": { "en": format!("The {slug}"), "nb": format!("Den {slug}") },
        "description": "Only for tests.", "version": version, "author": "Ann", "componentor": "0.1.0",
        "permissions": permissions, "functions": { "title": { "example": "a..." } },
    })
}

impl World {
    pub fn new() -> Self {
        Self {
            folder: tempfile::tempdir().unwrap(),
            launch: Arc::default(),
        }
    }

    /// The plugins of one copy of the site, with its own folder.
    pub fn plugins(&self, copy: &str) -> Plugins {
        let folder = self.folder.path().join(copy);
        let mut plugins = Plugins::new(folder, self.offered());
        plugins.launch = Arc::clone(&self.launch) as Arc<dyn Launch>;
        plugins.pace = Pace {
            gather: Duration::from_millis(100),
            trial: Duration::from_secs(60),
            at_most: Duration::from_secs(20),
            quick: Duration::from_millis(20),
            again: Duration::from_millis(500),
            hold: Duration::from_secs(20),
            // A Mac takes seconds to look at a program that is new to it.
            page: Duration::from_secs(25),
        };
        plugins
    }

    pub fn offered(&self) -> PathBuf {
        self.folder.path().join("offered")
    }

    pub fn started(&self) -> u32 {
        self.launch.started.load(Ordering::SeqCst)
    }

    /// Of ours, with this code: as it would be inside a program.
    pub fn ours(&self, manifest: &Value, code: &[u8]) -> Package {
        inside(&made(manifest, code, None))
    }

    /// The plugin of the tests, with elements. Each has the name of its folder, what is in its `element.json` and its template.
    pub fn with_elements(&self, manifest: &Value, elements: &[(&str, Value, &str)]) -> Package {
        inside(&made_with(manifest, asking(), None, elements))
    }

    /// One of the plugins of this repository, with everything in its folder.
    pub fn of_folder(&self, slug: &str, code: &[u8]) -> Package {
        self.of_folder_as(slug, code, app::contact::VERSION)
    }

    /// The same, as if it were this version.
    pub fn of_folder_as(&self, slug: &str, code: &[u8], version: &str) -> Package {
        fn read(folder: &Path, name: &str, files: &mut Vec<(String, Vec<u8>)>) {
            for file in std::fs::read_dir(folder).unwrap().map(Result::unwrap) {
                let name = format!("{name}/{}", file.file_name().into_string().unwrap());
                if file.path().is_dir() {
                    read(&file.path(), &name, files);
                } else {
                    files.push((name, std::fs::read(file.path()).unwrap()));
                }
            }
        }
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins").join(slug);
        let about = std::fs::read(folder.join("plugin.json")).unwrap();
        let mut about: Value = serde_json::from_slice(&about).unwrap();
        about["version"] = version.into();
        let mut files = vec![
            ("plugin.json".to_owned(), about.to_string().into_bytes()),
            ("plugin.wasm".to_owned(), code.to_vec()),
        ];
        if folder.join("elements").is_dir() {
            read(&folder.join("elements"), "elements", &mut files);
        }
        let files: Vec<_> = files
            .iter()
            .map(|(path, content)| (path.as_str(), content.as_slice()))
            .collect();
        inside(&package(&files, None, app::updates::programs::this()).unwrap())
    }

    /// The smallest one. It answers with its version.
    pub fn small(&self, slug: &str, version: &str) -> Package {
        self.ours(&manifest(slug, version, &[]), &code(version))
    }
}

fn inside(package: &Package) -> Package {
    Package::from_program(package.to_archive().as_slice(), app::updates::programs::this()).unwrap()
}

pub fn made(manifest: &Value, code: &[u8], key: Option<&SecretKey>) -> Package {
    let manifest = manifest.to_string();
    let files = [("plugin.json", manifest.as_bytes()), ("plugin.wasm", code)];
    package(&files, key, app::updates::programs::this()).unwrap()
}

fn made_with(manifest: &Value, code: &[u8], key: Option<&SecretKey>, elements: &[(&str, Value, &str)]) -> Package {
    let mut files = vec![
        ("plugin.json".to_owned(), manifest.to_string().into_bytes()),
        ("plugin.wasm".to_owned(), code.to_vec()),
    ];
    for (name, element, template) in elements {
        let mut element = element.clone();
        let mut words = format!("name = The {name}\ndescription = Only for tests.\n");
        for setting in element["settings"].as_array().into_iter().flatten() {
            words += &format!("setting-{0} = {0}\n", setting["name"].as_str().unwrap());
        }
        for (key, value) in [
            ("type", json!(format!("{}/{name}", manifest["slug"].as_str().unwrap()))),
            ("version", json!(1)),
            ("group", json!("text")),
            ("icon", json!("M4 4h16")),
        ] {
            if element.get(key).is_none() {
                element[key] = value;
            }
        }
        let folder = format!("elements/{name}");
        files.push((format!("{folder}/element.json"), element.to_string().into_bytes()));
        files.push((format!("{folder}/template.html"), template.as_bytes().to_vec()));
        files.push((format!("{folder}/languages/en.ftl"), words.into_bytes()));
    }
    let files: Vec<_> = files
        .iter()
        .map(|(path, content)| (path.as_str(), content.as_slice()))
        .collect();
    package(&files, key, app::updates::programs::this()).unwrap()
}

pub async fn plugins(app: &Application) -> Arc<Plugins> {
    app.resolve::<Plugins>().await.into()
}

/// Approve and install a version, as a command on the server.
pub async fn install(app: &Application, package: &Package) -> Result<Done, No> {
    let version = store::take_in(package).await.unwrap();
    let wish = Wish::Install {
        version,
        trusts_key: false,
    };
    change(app, wish).await
}

pub async fn change(app: &Application, wish: Wish) -> Result<Done, No> {
    plugins(app).await.change(wish, None).await.unwrap()
}

pub async fn now(app: &Application) -> Arc<Set> {
    plugins(app).await.now().await
}

/// What a plugin answers for a visitor, or that it can't.
async fn answer(app: &Application, slug: &str) -> Option<Result<Value, Failed>> {
    let set = now(app).await;
    let ready = set.plugin(slug)?;
    Some(ready.call(None, Purpose::Visitor, "title", &json!("a...")).await)
}

fn on(slug: &str) -> Wish {
    Wish::On(slug.to_owned())
}

fn off(slug: &str) -> Wish {
    Wish::Off(slug.to_owned())
}

/// What one visitor got: the number of the set, and what each plugin in it answered, twice.
type Seen = (i64, BTreeMap<String, [String; 2]>);

/// The site, with an address that calls every plugin at the beginning of a request and again at its end.
fn configure() -> ApplicationBuilder {
    app::configure().with_routing(|routing, _| {
        routing.api(|route: &mut Router| {
            route.get("/test/plugins", async |request: Request| {
                let set = plugins::of(&request);
                let mut seen = BTreeMap::<String, Vec<String>>::new();
                for _ in 0..2 {
                    // Some of the work of a page. The set may change meanwhile.
                    tokio::time::sleep(Duration::from_millis(15)).await;
                    for ready in plugins::of(&request).plugins() {
                        let said = ready.call(None, Purpose::Visitor, "title", &json!("a...")).await;
                        let said = said.map_err(|why| laravel::Error::msg(why.to_string()))?;
                        assert_eq!(said, json!(ready.entry.version));
                        let slug = ready.entry.slug.clone();
                        seen.entry(slug).or_default().push(ready.entry.version.clone());
                    }
                }
                Ok::<_, laravel::Error>(Json(json!([set.number, seen])))
            });
        });
    })
}

fn testing() -> Application {
    componentor_accounts::testing::prepare(configure(), env!("CARGO_MANIFEST_DIR"), "server").create()
}

/// Visitors who ask one after another until they're told to stop.
async fn visitors(app: &Application, stop: &AtomicBool, all: &Mutex<Vec<Seen>>) {
    app.scope(async || {
        while !stop.load(Ordering::SeqCst) {
            let page = app.get("/api/test/plugins").await;
            page.assert_ok();
            let seen: Seen = serde_json::from_str(&page.text()).unwrap();
            for said in seen.1.values() {
                assert_eq!(said[0], said[1], "a request saw two versions");
            }
            all.lock().unwrap().push(seen);
        }
    })
    .await;
}

/// Each number stands for one set, whoever saw it.
fn sets(all: &Mutex<Vec<Seen>>) -> BTreeMap<i64, BTreeMap<String, String>> {
    let mut sets = BTreeMap::new();
    for (number, seen) in all.lock().unwrap().iter() {
        let seen: BTreeMap<_, _> = seen
            .iter()
            .map(|(slug, said)| (slug.clone(), said[0].clone()))
            .collect();
        let first = sets.entry(*number).or_insert_with(|| seen.clone());
        assert_eq!(*first, seen, "set {number} was a mix");
    }
    sets
}

/// Everything that an administrator can do to one plugin, beside another one that stays.
async fn change_everything(app: &Application, world: &World) {
    let stays = async || assert_eq!(answer(app, "stays").await, Some(Ok(json!("1.0.0"))));
    let is = async |version: Option<&str>| {
        let said = answer(app, "goes").await.map(Result::unwrap);
        assert_eq!(said, version.map(|version| json!(version)));
        stays().await;
        // Visitors see each of them for a while.
        tokio::time::sleep(Duration::from_millis(120)).await;
    };
    let mut done = Vec::new();
    install(app, &world.small("stays", "1.0.0")).await.unwrap();
    stays().await;
    done.push(install(app, &world.small("goes", "1.0.0")).await.unwrap().action);
    is(Some("1.0.0")).await;
    done.push(install(app, &world.small("goes", "2.0.0")).await.unwrap().action);
    is(Some("2.0.0")).await;
    for (wish, version) in [
        (Wish::Back("goes".into()), Some("1.0.0")),
        (off("goes"), None),
        (on("goes"), Some("1.0.0")),
        (Wish::Remove("goes".into()), None),
        (on("goes"), Some("1.0.0")),
    ] {
        done.push(change(app, wish).await.unwrap().action);
        is(version).await;
    }
    let expected = [
        Action::PluginInstalled,
        Action::PluginUpdated,
        Action::PluginWentBack,
        Action::PluginOff,
        Action::PluginOn,
        Action::PluginRemoved,
        Action::PluginBroughtBack,
    ];
    assert_eq!(done, expected);
}

#[laravel::test(app = testing)]
async fn visitors_never_fail_or_see_a_mix_while_plugins_change(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let (stop, all) = (AtomicBool::new(false), Mutex::default());
    let changes = async {
        change_everything(&app, &world).await;
        stop.store(true, Ordering::SeqCst);
    };
    let visitor = || visitors(&app, &stop, &all);
    tokio::join!(visitor(), visitor(), visitor(), visitor(), changes);
    let sets = sets(&all);
    println!("{} requests saw {} sets", all.lock().unwrap().len(), sets.len());
    assert!(sets.len() >= 7, "visitors saw only {sets:?}");
    assert_eq!(logged("plugin_updated").await, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn two_copies_of_a_site_change_together() {
    with_two_copies(configure, env!("CARGO_MANIFEST_DIR"), async |one, two| {
        let world = World::new();
        for (app, name) in [(one, "one"), (two, "two")] {
            let mut plugins = world.plugins(name);
            // The other one looks every 50 ms, on a computer that may be busy.
            plugins.pace.gather = Duration::from_secs(1);
            app.swap(plugins);
        }
        let (stop, all) = (AtomicBool::new(false), Mutex::default());
        let look = async |app: &Application| {
            app.scope(async || {
                let plugins = plugins(app).await;
                while !stop.load(Ordering::SeqCst) {
                    plugins.follow().await.unwrap();
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            })
            .await;
        };
        let changes = async {
            one.scope(async || change_everything(one, &world).await).await;
            // The other copy may change something too, and both have it.
            let done = two.scope(async || change(two, off("stays")).await).await;
            assert_eq!(done.unwrap().action, Action::PluginOff);
            tokio::time::timeout(Duration::from_secs(20), async {
                while one.scope(async || answer(one, "stays").await).await.is_some() {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap();
            stop.store(true, Ordering::SeqCst);
        };
        let visitor = |app| visitors(app, &stop, &all);
        tokio::join!(
            visitor(one),
            visitor(one),
            visitor(two),
            visitor(two),
            look(one),
            look(two),
            changes
        );
        let sets = sets(&all);
        println!("{} requests saw {} sets", all.lock().unwrap().len(), sets.len());
        assert!(sets.len() >= 8, "visitors saw only {sets:?}");
        // What one copy has, the other one runs for itself.
        let programs = async |app: &Application| {
            app.scope(async || now(app).await.plugin("goes").unwrap().running().unwrap().program())
                .await
        };
        assert_ne!(programs(one).await, programs(two).await);
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_that_works_on_one_copy_only_is_installed_on_none() {
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |one, two| {
        let world = World::new();
        let mut first = world.plugins("one");
        first.pace.gather = Duration::from_secs(5);
        one.swap(first);
        let mut second = world.plugins("two");
        // Such as a disk that is full there.
        std::fs::write(world.folder.path().join("a file"), "").unwrap();
        second.folder = world.folder.path().join("a file");
        two.swap(second);
        let stop = AtomicBool::new(false);
        let look = async {
            two.scope(async || {
                while !stop.load(Ordering::SeqCst) {
                    plugins(two).await.follow().await.unwrap();
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await;
        };
        let try_it = async {
            let done = one
                .scope(async || install(one, &world.small("small", "1.0.0")).await)
                .await;
            stop.store(true, Ordering::SeqCst);
            done
        };
        let (done, ()) = tokio::join!(try_it, look);
        assert!(matches!(done, Err(No::Failed(why)) if why.what == "another-copy"));
        one.scope(async || {
            assert!(store::installed().await.unwrap().is_empty());
            assert!(now(one).await.plugin("small").is_none());
            assert_eq!(logged("plugin_failed").await, 1);
        })
        .await;
    })
    .await
    .unwrap();
}

/// Both begin at once. One of them wins, and nothing is half done.
#[tokio::test(flavor = "multi_thread")]
async fn of_two_changes_at_once_one_waits() {
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |one, two| {
        let world = World::new();
        one.swap(world.plugins("one"));
        two.swap(world.plugins("two"));
        let go = async |app: &Application, slug: &str| {
            app.scope(async || install(app, &world.small(slug, "1.0.0")).await)
                .await
        };
        let (first, second) = tokio::join!(go(one, "first"), go(two, "second"));
        let busy = [&first, &second]
            .into_iter()
            .filter(|done| **done == Err(No::Busy))
            .count();
        let worked = [&first, &second].into_iter().filter(|done| done.is_ok()).count();
        assert!(worked >= 1 && worked + busy == 2, "{first:?} {second:?}");
        one.scope(async || {
            assert_eq!(store::installed().await.unwrap().len(), worked);
            let numbers: Vec<i64> = db::table("package_sets")
                .order_by("number")
                .pluck("number")
                .await
                .unwrap();
            assert_eq!(numbers, (1..=i64::try_from(worked).unwrap()).collect::<Vec<_>>());
        })
        .await;
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn a_version_that_fails_leaves_everything_as_it_was(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    install(&app, &world.small("small", "1.0.0")).await.unwrap();
    let program = now(&app).await.plugin("small").unwrap().running().unwrap().program();
    let broken = world.ours(&manifest("small", "2.0.0", &[]), b"\0asm\x01\0\0\0");
    let failed = install(&app, &broken).await;
    assert!(matches!(failed, Err(No::Failed(why)) if why.what == "start"));
    // It starts, and doesn't know the function that its own example calls.
    let mut unknown = manifest("small", "3.0.0", &[]);
    unknown["functions"] = json!({ "nothing": { "example": null } });
    let failed = install(&app, &world.ours(&unknown, asking())).await;
    assert!(matches!(failed, Err(No::Failed(why)) if why.what == "example" && why.detail.contains("nothing")));
    let set = now(&app).await;
    let ready = set.plugin("small").unwrap();
    assert_eq!(
        (ready.entry.version.as_str(), ready.running().unwrap().program()),
        ("1.0.0", program)
    );
    assert_eq!(answer(&app, "small").await, Some(Ok(json!("1.0.0"))));
    assert_eq!(logged("plugin_failed").await, 2);
    let last = store::last_change().await.unwrap().unwrap();
    assert_eq!((last.state.as_str(), last.version.as_str()), (store::FAILED, "3.0.0"));
    // The next one goes on as usual.
    install(&app, &world.small("small", "4.0.0")).await.unwrap();
    assert_eq!(answer(&app, "small").await, Some(Ok(json!("4.0.0"))));
}

/// Somebody who can write to the disk or in the database can't bring in other code.
#[laravel::test]
async fn code_that_was_changed_afterwards_never_runs(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    install(&app, &world.small("small", "1.0.0")).await.unwrap();
    // On the disk, the site puts back what was signed.
    let digest = now(&app).await.plugin("small").unwrap().entry.digest.clone();
    let file = world
        .folder
        .path()
        .join("one/packages/small")
        .join(digest)
        .join("plugin.wasm");
    std::fs::write(&file, code("changed")).unwrap();
    app.swap(world.plugins("one"));
    assert_eq!(answer(&app, "small").await, Some(Ok(json!("1.0.0"))));
    assert_eq!(std::fs::read(&file).unwrap(), code("1.0.0"));
    // In the database, it's as if it weren't there, and the site goes on.
    let theirs = SecretKey::make("theirs");
    let other = made(&manifest("small", "1.0.0", &[]), &code("changed"), Some(&theirs));
    let other = store::take_in(&other).await.unwrap();
    let mine = store::installed().await.unwrap()[0].version_id;
    db::table("package_parts")
        .filter(col("version_id").eq(mine))
        .delete()
        .await
        .unwrap();
    db::table("package_parts")
        .filter(col("version_id").eq(other))
        .update(db::values! { version_id: mine })
        .await
        .unwrap();
    app.swap(world.plugins("one"));
    let set = now(&app).await;
    assert!(set.plugin("small").unwrap().trouble().is_some());
    assert!(matches!(answer(&app, "small").await, Some(Err(Failed::CannotStart(_)))));
    app.get("/").await.assert_ok();
}

#[laravel::test]
async fn who_signed_it_decides_what_it_takes(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let theirs = SecretKey::make("theirs");
    let by = |key: Option<&SecretKey>, version: &str| made(&manifest("small", version, &[]), &code(version), key);
    // A key that nobody has approved.
    assert_eq!(install(&app, &by(Some(&theirs), "1.0.0")).await, Err(No::KeyFirst));
    let version = store::take_in(&by(Some(&theirs), "1.0.0")).await.unwrap();
    let wish = Wish::Install {
        version,
        trusts_key: true,
    };
    change(&app, wish).await.unwrap();
    assert_eq!(logged("plugin_key_approved").await, 1);
    // It is now, for this one and others.
    install(&app, &by(Some(&theirs), "1.1.0")).await.unwrap();
    // Ours is another one than the name belongs to.
    assert_eq!(install(&app, &world.small("small", "2.0.0")).await, Err(No::KeyFirst));
    // Nobody has signed it. That's only for development.
    assert_eq!(install(&app, &by(None, "3.0.0")).await, Err(No::NotNow));
    let offered = world.offered().join("small");
    std::fs::create_dir_all(&offered).unwrap();
    by(None, "3.0.0").write_to(&offered).unwrap();
    let refused = plugins(&app).await.take_from_folder("small".into()).await.unwrap();
    assert_eq!(refused.unwrap_err().as_str(), "unsigned");
    let mut development = world.plugins("one");
    development.may_be_unsigned = true;
    app.swap(development);
    let version = plugins(&app)
        .await
        .take_from_folder("small".into())
        .await
        .unwrap()
        .unwrap();
    let wish = Wish::Install {
        version,
        trusts_key: true,
    };
    change(&app, wish).await.unwrap();
    assert_eq!(answer(&app, "small").await, Some(Ok(json!("3.0.0"))));
    // The same database on a real site doesn't run it.
    app.swap(world.plugins("one"));
    assert!(now(&app).await.plugin("small").unwrap().trouble().is_some());
}

/// Where one server has the sites of many people, only ours run, also when somebody approved another one before.
#[laravel::test]
async fn a_server_can_let_in_only_ours(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let theirs = SecretKey::make("theirs");
    let by = |version: &str| made(&manifest("small", version, &[]), &code(version), Some(&theirs));
    let version = store::take_in(&by("1.0.0")).await.unwrap();
    let approved = |version| Wish::Install {
        version,
        trusts_key: true,
    };
    change(&app, approved(version)).await.unwrap();
    install(&app, &world.small("mine", "1.0.0")).await.unwrap();

    let only_ours = || {
        let mut plugins = world.plugins("one");
        plugins.only_ours = true;
        // Not even in development.
        plugins.may_be_unsigned = true;
        plugins
    };
    app.swap(only_ours());
    assert!(now(&app).await.plugin("small").unwrap().trouble().is_some());
    assert_eq!(answer(&app, "mine").await, Some(Ok(json!("1.0.0"))));
    app.get("/").await.assert_ok();
    // Neither from the folder, nor as a file, nor one that was seen before.
    let offered = world.offered().join("small");
    std::fs::create_dir_all(&offered).unwrap();
    by("2.0.0").write_to(&offered).unwrap();
    let refused = plugins(&app).await.take_from_folder("small".into()).await.unwrap();
    assert_eq!(refused.unwrap_err().as_str(), "only-ours");
    let file = std::io::Cursor::new(by("2.0.0").to_archive());
    let refused = plugins(&app).await.take_file(file).await.unwrap();
    assert_eq!(refused.unwrap_err().as_str(), "only-ours");
    let seen = store::take_in(&by("2.0.0")).await.unwrap();
    assert_eq!(change(&app, approved(seen)).await, Err(No::NotNow));
    // Ours still get newer ones.
    install(&app, &world.small("mine", "2.0.0")).await.unwrap();
    assert_eq!(answer(&app, "mine").await, Some(Ok(json!("2.0.0"))));
}

async fn asks(app: &Application, person: Option<Uuid>, question: Value) -> Result<Value, String> {
    let set = now(app).await;
    let asker = set.plugin("asker").unwrap();
    let answer = asker.call(person, Purpose::Saving, "ask", &question).await;
    answer.map_err(|why| why.to_string())
}

#[laravel::test]
async fn a_plugin_reads_only_what_was_approved(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    let bread = ann.write("post", "Bread", "Rye").await;
    ann.act(&bread, "publish").await;
    ann.write("post", "Secret plans", "Not yet").await;
    let editor = invited(&mut ann, BO, "editor").await;
    drop(editor);
    let (ann, bo) = (id_of(&app, ANN.1).await, id_of(&app, BO.1).await);
    let users = || json!({ "ask": "users" });
    let posts = || json!({ "ask": "published", "type": "post" });

    install(&app, &world.ours(&manifest("asker", "1.0.0", &[]), asking()))
        .await
        .unwrap();
    for (question, needs) in [(users(), "read-users"), (posts(), "read-published:post")] {
        let no = asks(&app, None, question).await.unwrap_err();
        assert!(no.contains(needs), "{no}");
    }
    let may_read = world.ours(&manifest("asker", "2.0.0", &["read-published:post"]), asking());
    install(&app, &may_read).await.unwrap();
    let found = asks(&app, None, posts()).await.unwrap();
    assert_eq!(found["entries"][0]["title"], "Bread");
    assert_eq!(found["entries"].as_array().unwrap().len(), 1, "drafts stay secret");
    assert!(
        asks(&app, None, json!({ "ask": "published", "type": "page" }))
            .await
            .is_err()
    );
    assert!(asks(&app, None, users()).await.is_err());

    let may_see = world.ours(&manifest("asker", "3.0.0", &["read-users"]), asking());
    install(&app, &may_see).await.unwrap();
    // The version before could read posts. This one asks for something else.
    assert!(asks(&app, None, posts()).await.is_err());
    assert_eq!(
        asks(&app, Some(ann), users()).await.unwrap()["users"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let no = asks(&app, Some(bo), users()).await.unwrap_err();
    assert!(no.contains("may not see the users"), "{no}");
    // What it isn't told is that there's more to ask for.
    assert!(asks(&app, None, json!({ "ask": "passwords" })).await.is_err());
    // Going back takes back what the newer version was allowed.
    change(&app, Wish::Back("asker".into())).await.unwrap();
    assert!(asks(&app, None, users()).await.is_err());
    assert!(asks(&app, None, posts()).await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_that_keeps_failing_is_paused_on_every_copy() {
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |one, two| {
        let world = World::new();
        one.swap(world.plugins("one"));
        two.swap(world.plugins("two"));
        one.scope(async || {
            let package = world.ours(&manifest("asker", "1.0.0", &[]), asking());
            install(one, &package).await.unwrap();
            let set = now(one).await;
            let asker = set.plugin("asker").unwrap();
            let mut calls = 0;
            while !matches!(
                asker.call(None, Purpose::Visitor, "panic", &json!(null)).await,
                Err(Failed::Paused(_))
            ) {
                calls += 1;
                assert!(calls < 50, "it's never paused");
            }
            tokio::time::timeout(Duration::from_secs(20), async {
                while store::installed().await.unwrap()[0].paused_at.is_none() {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap();
            assert_eq!(logged("plugin_paused").await, 1);
        })
        .await;
        for app in [one, two] {
            app.scope(async || {
                let plugins = plugins(app).await;
                plugins.follow().await.unwrap();
                assert!(matches!(answer(app, "asker").await, Some(Err(Failed::Paused(_)))));
                // The copy that wrote it down may still be about to use the new set.
                tokio::time::timeout(Duration::from_secs(20), async {
                    while now(app).await.plugin("asker").unwrap().running().is_some() {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                })
                .await
                .unwrap();
            })
            .await;
        }
        // Somebody lets it go on, and it has a new start on both.
        two.scope(async || {
            assert_eq!(change(two, on("asker")).await.unwrap().action, Action::PluginResumed);
            assert_eq!(answer(two, "asker").await, Some(Ok(json!("a…"))));
        })
        .await;
        one.scope(async || {
            plugins(one).await.follow().await.unwrap();
            assert_eq!(answer(one, "asker").await, Some(Ok(json!("a…"))));
        })
        .await;
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn what_was_removed_comes_back_for_thirty_days(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    install(&app, &world.small("small", "1.0.0")).await.unwrap();
    install(&app, &world.small("small", "2.0.0")).await.unwrap();
    // Somebody looked at this one, and never approved it.
    store::take_in(&world.small("other", "1.0.0")).await.unwrap();
    change(&app, Wish::Remove("small".into())).await.unwrap();
    let tidy = async || clean_up(plugins(&app).await).await.unwrap();
    app.travel(23.hours());
    tidy().await;
    assert_eq!(count("package_versions").await, 3);
    app.travel(28.days());
    tidy().await;
    assert_eq!(count("package_versions").await, 2, "nobody approved the other one");
    change(&app, on("small")).await.unwrap();
    assert_eq!(answer(&app, "small").await, Some(Ok(json!("2.0.0"))));
    assert!(world.folder.path().join("one/packages/small").is_dir());

    change(&app, Wish::Remove("small".into())).await.unwrap();
    app.travel(31.days());
    tidy().await;
    for table in ["installed_packages", "package_versions", "package_parts"] {
        assert_eq!(count(table).await, 0, "{table}");
    }
    assert!(!world.folder.path().join("one/packages/small").exists());
    assert_eq!(change(&app, on("small")).await, Err(No::NotNow));
    // What happened is still in the log.
    assert_eq!(logged("plugin_removed").await, 2);
}

#[laravel::test]
async fn a_set_that_somebody_forgot_holds_nobody_up_for_long(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    db::table("package_sets")
        .insert(db::values! {
            id: laravel::str::uuid7(), number: 1, state: "preparing", content: r#"{"installed":0,"plugins":[]}"#,
            slug: "gone", version: "1.0.0", made_at: componentor_accounts::session::now(),
        })
        .await
        .unwrap();
    assert_eq!(install(&app, &world.small("small", "1.0.0")).await, Err(No::Busy));
    app.travel(4.minutes());
    install(&app, &world.small("small", "1.0.0")).await.unwrap();
    let states: Vec<String> = db::table("package_sets")
        .order_by("number")
        .pluck("state")
        .await
        .unwrap();
    assert_eq!(states, ["failed", "current"]);
}

static QUERIES: LazyLock<Mutex<HashMap<String, usize>>> = LazyLock::new(Mutex::default);

/// No program, and no question to the database for a page or an entry that is published.
#[laravel::test]
async fn a_site_without_plugins_does_nothing_extra(app: Application) {
    let world = World::new();
    let mut ann = ann(&app).await;
    app.swap(world.plugins("one"));
    // The first request looks once.
    app.get("/").await.assert_ok();
    let about_plugins = |sql: &str| sql.contains("package") || sql.contains("installed_");
    db::listen(move |query| {
        if about_plugins(&query.sql) {
            *QUERIES.lock().unwrap().entry(query.sql.to_string()).or_default() += 1;
        }
    });
    for _ in 0..5 {
        app.get("/").await.assert_ok();
    }
    let bread = ann.write("post", "Bread", "Rye").await;
    ann.act(&bread, "publish").await;
    app.get("/post/bread").await.assert_ok();
    plugins(&app).await.tell_all();
    assert_eq!(*QUERIES.lock().unwrap(), HashMap::new());
    assert_eq!(world.started(), 0);
    assert!(!world.folder.path().join("one").exists());
    assert_eq!(now(&app).await.number, 0);
}

#[laravel::test]
async fn a_site_can_run_without_its_plugins(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    install(&app, &world.small("small", "1.0.0")).await.unwrap();
    let without = world.plugins("two");
    without.turn_off();
    app.swap(without);
    let before = world.started();
    app.get("/").await.assert_ok();
    plugins(&app).await.follow().await.unwrap();
    assert_eq!(answer(&app, "small").await, None);
    assert_eq!(change(&app, on("small")).await, Err(No::WithoutPlugins));
    assert_eq!(world.started(), before);
    // The one that is in the way can be turned off. The others are back the next time.
    change(&app, off("small")).await.unwrap();
    app.swap(world.plugins("one"));
    assert_eq!(answer(&app, "small").await, None);
    change(&app, on("small")).await.unwrap();
    assert_eq!(answer(&app, "small").await, Some(Ok(json!("1.0.0"))));
}

#[laravel::test]
async fn the_commands_do_what_the_page_does(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let theirs = SecretKey::make("theirs");
    let package = made(
        &manifest("small", "1.0.0", &["read-users"]),
        &code("1.0.0"),
        Some(&theirs),
    );
    let file = world.folder.path().join("small.tar.gz");
    std::fs::write(&file, package.to_archive()).unwrap();
    let install = format!("plugins:install {}", file.display());
    // Without a person to ask, it says what it takes.
    app.command(&format!("{install} --yes")).await.assert_failed();
    app.command(&format!("{install} --trust-key")).await.assert_failed();
    assert_eq!(count("installed_packages").await, 0);
    app.command(&format!("{install} --yes --trust-key"))
        .await
        .assert_successful();
    assert_eq!(answer(&app, "small").await, Some(Ok(json!("1.0.0"))));
    app.command("plugins").await.assert_successful();
    let offered = world.offered().join("small");
    std::fs::create_dir_all(&offered).unwrap();
    let newer = made(&manifest("small", "2.0.0", &[]), &code("2.0.0"), Some(&theirs));
    newer.write_to(&offered).unwrap();
    app.command("plugins:update small --yes").await.assert_successful();
    assert_eq!(answer(&app, "small").await, Some(Ok(json!("2.0.0"))));
    for (command, version) in [
        ("plugins:back small", Some("1.0.0")),
        ("plugins:off small", None),
        ("plugins:on small", Some("1.0.0")),
        ("plugins:remove small", None),
    ] {
        app.command(command).await.assert_successful();
        let said = answer(&app, "small").await.map(Result::unwrap);
        assert_eq!(said, version.map(|version| json!(version)), "{command}");
    }
    app.command("plugins:off small").await.assert_failed();
    // The server did it.
    let who: Vec<Uuid> = db::table("audit_log")
        .filter(col("action").like("plugin%"))
        .pluck("person_id")
        .await
        .unwrap();
    assert!(who.len() >= 6 && who.iter().all(Uuid::is_nil));
}

/// Whoever approves on the server sees as much as on the page.
#[laravel::test]
async fn the_command_says_what_a_version_adds(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let shop = |slug: &str, version: &str, page: &str| {
        let mut all = manifest(slug, version, &[]);
        all["pages"] = json!([{ "key": "orders", "name": page, "function": "ask" }]);
        all["functions"] = json!({ "ask": { "example": { "ask": "now" } } });
        all
    };
    install(&app, &world.ours(&shop("orders", "2.0.0", "Orders"), asking()))
        .await
        .unwrap();
    let theirs = SecretKey::make("theirs");
    for (manifest, says) in [
        (
            shop("orders", "1.0.0", "Orders"),
            [
                "This is an older version. The site has 2.0.0 now.",
                "which it calls `Orders`",
            ],
        ),
        (
            shop("order", "2.0.0", "Lost ones"),
            [
                "The site has `orders`, which has almost the same name.",
                "which it calls `Lost ones`",
            ],
        ),
    ] {
        let file = world.folder.path().join("one.tar.gz");
        std::fs::write(&file, made(&manifest, asking(), Some(&theirs)).to_archive()).unwrap();
        let said = app.command(&format!("plugins:install {}", file.display())).await;
        let all = format!("{}{}", said.output(), said.error_output());
        for line in says {
            assert!(all.contains(line), "{line}: {all}");
        }
    }
}

/// Even when the page forgets to ask.
#[laravel::test]
async fn only_who_may_changes_plugins(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    install(&app, &world.small("small", "1.0.0")).await.unwrap();
    drop(invited(&mut ann, BO, "editor").await);
    let by = By {
        person: id_of(&app, BO.1).await,
        ip: ann.ip,
    };
    let no = plugins(&app).await.change(off("small"), Some(by)).await.unwrap();
    assert_eq!(no, Err(No::NotAllowed));
    assert!(answer(&app, "small").await.is_some());
}

struct Nobody;

#[async_trait]
impl Site for Nobody {
    async fn answer(&self, _: &str, _: Value) -> Result<Value, String> {
        Err("nobody asks here".to_owned())
    }
}

#[tokio::test]
async fn the_server_runs_a_plugin_in_a_program_of_its_own() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("plugin.wasm");
    std::fs::write(&file, code("here I am")).unwrap();
    let programs = Programs {
        instead: Some(PathBuf::from(PROGRAM)),
    };
    let host = Host::new(
        folder.path().join("code"),
        VERSION,
        Arc::new(programs),
        Settings::default(),
    );
    let plugin = host.start("small", &file, Arc::new(Nobody)).await.unwrap();
    assert_ne!(plugin.program(), std::process::id());
    let answer = plugin.call(Purpose::Background, "anything", &json!(null)).await;
    assert_eq!(answer, Ok(json!("here I am")));
    assert!(plugin.walls().iter().any(|wall| wall.is_up), "{:?}", plugin.walls());
}

/// After an upgrade, the program on the disk is another one than the server that still runs.
#[test]
fn a_program_of_another_version_does_nothing() {
    for work in [COMPILE, RUN] {
        for asked in [&["0.0.1"][..], &[], &[VERSION, "more"]] {
            let ended = Command::new(PROGRAM).arg(work).args(asked).output().unwrap();
            assert_eq!(ended.status.code(), Some(OTHER_VERSION), "{work} {asked:?}");
            assert!(ended.stdout.is_empty());
        }
    }
}

/// Its examples take 25 seconds together, however fast the computer is.
fn slow(world: &World) -> Package {
    let mut all = manifest("slow", "1.0.0", &[]);
    let example = json!({ "element": { "type": "slow/one-0" }, "language": "en", "entry": null });
    all["functions"] = json!({ "gives": { "example": example } });
    let names: Vec<_> = (0..50).map(|number| format!("one-{number}")).collect();
    let element = json!({
        "settings": [{ "name": "question", "type": "text", "max": 500 }],
        "given": { "said": "text", "name": "text", "page": "text" },
        "example": { "props": { "question": "work 500" }, "given": { "said": "" } },
    });
    let elements: Vec<_> = names
        .iter()
        .map(|name| (name.as_str(), element.clone(), "<p>{{ given.said }}</p>"))
        .collect();
    all["elements"] = names
        .iter()
        .map(|name| (name.clone(), json!({ "function": "gives" })))
        .collect();
    world.with_elements(&all, &elements)
}

/// Whoever turns one off can't wait until another one has been tried, on this copy of the site or on another one.
#[laravel::test]
async fn turning_off_goes_before_a_trial(_app: Application) -> laravel::Result<()> {
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |one, two| {
        let world = World::new();
        one.swap(world.plugins("one"));
        two.swap(world.plugins("two"));
        let version = one
            .scope(async || {
                let small = world.small("small", "1.0.0");
                install(one, &small).await.unwrap();
                store::take_in(&slow(&world)).await.unwrap()
            })
            .await;
        for other in [one, two] {
            let on = Wish::On("small".into());
            one.scope(async || drop(change(one, on).await)).await;
            let trial = one.scope(async || {
                let wish = Wish::Install {
                    version,
                    trusts_key: false,
                };
                change(one, wish).await
            });
            let off = other.scope(async || {
                while store::now_and_next().await.unwrap().1.is_none() {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
                let began = Instant::now();
                let off = change(other, Wish::Off("small".into())).await;
                (off, began.elapsed())
            });
            let (tried, (off, took)) = tokio::join!(trial, off);
            assert_eq!(off.unwrap().action, Action::PluginOff);
            assert!(took < Duration::from_secs(10), "{took:?}");
            let Err(No::Failed(why)) = tried else {
                panic!("{tried:?}");
            };
            assert_eq!(why.what, "gave-way");
            let content = other
                .scope(async || store::now_and_next().await.unwrap().0.unwrap().content().unwrap())
                .await;
            assert!(content.plugins.is_empty(), "{content:?}");
        }
    })
    .await
}

#[laravel::test]
async fn a_trial_has_one_time_for_all_examples(app: Application) {
    let world = World::new();
    let mut plugins = world.plugins("one");
    plugins.pace.trial = Duration::from_secs(3);
    app.swap(plugins);
    let slow = slow(&world);
    let Err(No::Failed(why)) = install(&app, &slow).await else {
        panic!("it has more time than that");
    };
    assert_eq!(
        (why.what, why.detail.as_str()),
        ("example", "its examples take more than 3 seconds together")
    );
}
