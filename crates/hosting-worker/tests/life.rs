//! The whole life of a real site. These need the image of the server, so they only run when they're told which:
//!
//! ```text
//! docker build -t componentor-server ../..
//! HOSTING_TEST_IMAGE=componentor-server HOSTING_TEST_IMAGE_BEFORE=<the version before> \
//!   cargo test --test life -- --ignored docker
//! ```
//!
//! For the one with a cluster, `tests/cluster.sh` starts a cluster of its own and stops it again.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use componentor_hosting_worker::copies::{self, BackupKey, Copies, Which};
use componentor_hosting_worker::docker::Docker;
use componentor_hosting_worker::folder::Folder;
use componentor_hosting_worker::kubernetes::{Cluster, Kubernetes};
use componentor_hosting_worker::settings::{ForKubernetes, Template};
use componentor_hosting_worker::{Driver, Found, Is, Site, Uuid, now};

fn setting(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name}"))
}

fn template(address: &str) -> Template {
    Template {
        image: setting("HOSTING_TEST_IMAGE"),
        address: address.into(),
        sign_in_from: "http://localhost:1".into(),
        sign_in_asks: None,
        trusted_proxies: String::new(),
        picture_megabytes: 100,
        memory_megabytes: 512,
    }
}

/// One that no other test has.
fn site() -> Site {
    let mut random = [0; 16];
    getrandom::fill(&mut random).unwrap();
    Site {
        id: Uuid::from_bytes(random),
        name: "bakery".into(),
    }
}

/// `inside` runs the site's own program in its container with some words, and says what it answered.
async fn live(driver: &impl Driver, folder: &Folder, site: &Site, inside: impl Fn(&[&str]) -> String) {
    let is = async || {
        let found = driver.found().await.unwrap();
        found.into_iter().find(|one| one.site.id == site.id).map(|one| one.is)
    };
    assert_eq!(is().await, None);
    driver.run(site).await.unwrap();
    assert!(matches!(is().await, Some(Is::Running(_))));
    // Something that must survive all of the rest.
    let set_up = [
        "setup",
        "--title=Bakery",
        "--name=Ann",
        "--email=ann@bakery.example",
        "--language=en",
        "--no-contact",
    ];
    inside(&set_up);
    let has_ann = || inside(&["login", "ann@bakery.example"]).contains("/dashboard/");
    assert!(has_ann());

    driver.stop(site).await.unwrap();
    driver.stop(site).await.unwrap();
    assert_eq!(is().await, Some(Is::Stopped));
    driver.run(site).await.unwrap();
    assert!(has_ann());

    let deleted_at = now();
    assert!(driver.keep(site, deleted_at).await.unwrap());
    assert_eq!(is().await, Some(Is::Kept(deleted_at)));
    assert!(std::fs::metadata(folder.backup(site.id)).unwrap().len() > 100_000);
    driver.bring_back(site).await.unwrap();
    assert_eq!(is().await, Some(Is::Stopped));
    assert!(!folder.backup(site.id).exists());
    driver.run(site).await.unwrap();
    assert!(has_ann());

    // A second time, and then for good.
    assert!(driver.keep(site, deleted_at).await.unwrap());
    driver.erase(site).await.unwrap();
    assert_eq!(is().await, None);
}

fn backup_key() -> BackupKey {
    "5a".repeat(32).parse().unwrap()
}

fn with_copies(home: &Path) -> Folder {
    let folder = Folder::new(home.to_owned());
    folder.begin_here().unwrap();
    let copies = folder.copies();
    folder.with_copies(Copies::new(copies, backup_key()))
}

/// Three programs with the same folder: one that has the version before, one with the newest, and one with a version that
/// doesn't work. And one that has only the copies, as on a new computer.
struct Four<D> {
    before: D,
    newest: D,
    broken: D,
    elsewhere: D,
}

async fn found(driver: &impl Driver, site: &Site) -> Found {
    let all = driver.found().await.unwrap();
    all.into_iter().find(|one| one.site.id == site.id).unwrap()
}

/// A site gets a new version, goes back from a bad one by itself, and comes back after everything but its copy was lost.
/// `lose` takes the site away, and what is known about it.
async fn grows(
    with: &Four<impl Driver>,
    (here, there): (&Folder, &Folder),
    site: &Site,
    inside: impl Fn(&[&str]) -> String,
    lose: impl Fn(),
) {
    with.before.run(site).await.unwrap();
    let set_up = [
        "setup",
        "--title=Bakery",
        "--name=Ann",
        "--email=ann@bakery.example",
        "--language=nb",
        "--no-contact",
    ];
    inside(&set_up);
    let has_ann = || inside(&["login", "ann@bakery.example"]).contains("/dashboard/");
    assert!(!found(&with.before, site).await.about.is_older && found(&with.newest, site).await.about.is_older);

    assert_eq!(with.newest.upgrade(site).await, Ok(true));
    let now_it_is = found(&with.newest, site).await;
    assert!(matches!(now_it_is.is, Is::Running(_)) && !now_it_is.about.is_older);
    assert!(has_ann());
    // The walls around plugins hold with nothing but what a site has here. Trying a plugin out runs its code.
    for plugin in ["email", "forms"] {
        inside(&["plugins:install", plugin, "--yes"]);
    }
    let plugins = inside(&["plugins"]);
    assert!(
        plugins.contains("email") && plugins.contains("forms") && !plugins.contains("not installed"),
        "{plugins}"
    );

    assert_eq!(with.broken.upgrade(site).await, Ok(false));
    assert!(with.broken.is_held().unwrap() && !with.newest.is_held().unwrap());
    let back = found(&with.newest, site).await;
    assert!(matches!(back.is, Is::Running(_)) && !back.about.is_older && !back.about.is_changing);
    assert!(has_ann());

    with.newest.copy(site, now()).await.unwrap();
    assert!(has_ann() && found(&with.newest, site).await.about.copied_at.is_some());
    let copies = here.copies();
    lose();
    let brought = |replaces| copies::restore(there, &[backup_key()], &copies, Which::All, replaces, now()).unwrap();
    assert!(brought(false)[0].contains("will be made from its copy"));
    assert!(matches!(found(&with.elsewhere, site).await.is, Is::Kept(_)));
    with.elsewhere.bring_back(site).await.unwrap();
    with.elsewhere.run(site).await.unwrap();
    assert!(has_ann());

    // The site is there, and its owner wants what it was. Without the word for it, nothing happens to it.
    assert!(brought(false)[0].contains("was left as it is"));
    assert!(brought(true)[0].contains("will be made from its copy"));
    assert!(found(&with.elsewhere, site).await.about.is_to_restore);
    with.elsewhere.replace(site, now()).await.unwrap();
    with.elsewhere.bring_back(site).await.unwrap();
    with.elsewhere.run(site).await.unwrap();
    assert!(has_ann());
    assert!(with.elsewhere.keep(site, now()).await.unwrap());
    with.elsewhere.erase(site).await.unwrap();
}

/// A version that ends at once.
fn broken_image() -> String {
    let name = format!("componentor-broken-{}", std::process::id());
    let from = format!("FROM {}\nCMD [\"no-such-word\"]\n", setting("HOSTING_TEST_IMAGE"));
    let mut build = Command::new("docker")
        .args(["build", "--quiet", "--tag", &name, "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut build.stdin.take().unwrap(), from.as_bytes()).unwrap();
    assert!(build.wait().unwrap().success());
    name
}

#[tokio::test]
#[ignore = "needs Docker, the image of the server, and that of the version before"]
async fn docker_brings_new_versions_and_restores_copies() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let (home, new_home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (here, there) = (with_copies(home.path()), with_copies(new_home.path()));
    let broken = broken_image();
    let driver = |folder: &Folder, image: &str| {
        let mut template = template("http://localhost:{port}");
        template.image = image.into();
        Docker::new(folder.clone(), template)
    };
    let with = Four {
        before: driver(&here, &setting("HOSTING_TEST_IMAGE_BEFORE")),
        newest: driver(&here, &setting("HOSTING_TEST_IMAGE")),
        broken: driver(&here, &broken),
        elsewhere: driver(&there, &setting("HOSTING_TEST_IMAGE")),
    };
    let site = site();
    let name = format!("componentor-site-{}", site.id);
    let inside = |words: &[&str]| {
        let call = [&["exec", &name, "/app/componentor-server"], words].concat();
        let output = Command::new("docker").args(call).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    grows(&with, (&here, &there), &site, inside, || remove(&site)).await;
    let _ = Command::new("docker").args(["image", "rm", &broken]).output();
}

#[tokio::test]
#[ignore = "needs Docker and the image of the server"]
async fn docker() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::new(home.path().to_owned());
    folder.begin_here().unwrap();
    let driver = Docker::new(folder.clone(), template("http://localhost:{port}"));
    let site = site();
    let name = format!("componentor-site-{}", site.id);
    let docker = |words: &[&str]| {
        let output = Command::new("docker").args(words).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    let inside = |words: &[&str]| docker(&[&["exec", &name, "/app/componentor-server"], words].concat());
    live(&driver, &folder, &site, inside).await;
    assert_eq!(
        docker(&["ps", "--all", "--quiet", "--filter", &format!("name={}", site.id)]),
        ""
    );
    assert_eq!(
        docker(&["volume", "ls", "--quiet", "--filter", &format!("name={}", site.id)]),
        ""
    );
}

/// The driver with one of the images, for the cluster that `tests/cluster.sh` started.
fn cluster_driver(folder: &Folder, image: &str) -> Kubernetes {
    let cluster = Cluster::at(
        setting("HOSTING_TEST_CLUSTER"),
        setting("HOSTING_TEST_CREDENTIALS").into(),
    )
    .unwrap();
    let with = ForKubernetes {
        namespace: "sites".into(),
        backups_claim: "backups".into(),
        storage_class: None,
        disk: "1Gi".into(),
        ingress_class: Some("example".into()),
        ingress_annotations: BTreeMap::from([("example.com/a".into(), "b".into())]),
    };
    let mut template = template("https://{name}.sites.example");
    template.image = image.into();
    Kubernetes::new(cluster, folder.clone(), template, with)
}

#[tokio::test]
#[ignore = "needs a cluster, which tests/cluster.sh starts"]
async fn kubernetes() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let home = PathBuf::from(setting("HOSTING_TEST_FOLDER"));
    let folder = with_copies(&home);
    let newest = || cluster_driver(&folder, &setting("HOSTING_TEST_IMAGE"));
    let site = site();
    let container = setting("HOSTING_TEST_CONTAINER");
    let kubectl = |words: &[&str]| {
        let output = Command::new("docker")
            .args(["exec", &container, "kubectl", "-n", "sites"])
            .args(words)
            .output();
        let output = output.unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    let deployment = format!("deployment/site-{}", site.id);
    let inside = |words: &[&str]| kubectl(&[&["exec", &deployment, "--", "/app/componentor-server"], words].concat());
    let all = "all,secret,pvc,ingress";
    let ours = "componentor.com/hosted-site";
    let left = || kubectl(&["get", all, "-l", ours, "-o", "name"]);
    live(&newest(), &folder, &site, inside).await;
    assert_eq!(left(), "");

    // The same folder everywhere, because the backups of this cluster are in one place.
    let with = Four {
        before: cluster_driver(&folder, &setting("HOSTING_TEST_IMAGE_BEFORE")),
        newest: newest(),
        broken: cluster_driver(&folder, &setting("HOSTING_TEST_IMAGE_BROKEN")),
        elsewhere: newest(),
    };
    let lose = || {
        kubectl(&["delete", "deployment,service,ingress,secret,pvc", "-l", ours, "--wait"]);
        std::fs::remove_dir_all(home.join(site.id.to_string())).unwrap();
    };
    grows(&with, (&folder, &folder), &site, inside, lose).await;
    assert_eq!(left(), "");
}

fn docker_driver(home: &Path, image: &str) -> (Folder, Docker) {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let folder = Folder::new(home.to_owned());
    folder.begin_here().unwrap();
    let mut template = template("http://localhost:{port}");
    template.image = image.into();
    (folder.clone(), Docker::new(folder, template))
}

fn remove(site: &Site) {
    let name = format!("componentor-site-{}", site.id);
    let _ = Command::new("docker").args(["rm", "--force", &name]).output();
    let _ = Command::new("docker").args(["volume", "rm", &name]).output();
}

/// The first start failed, as when the image can't be pulled or there's no room. Its owner must be able to delete it.
#[tokio::test]
#[ignore = "needs Docker and the image of the server"]
async fn docker_deletes_a_site_that_never_came_up() {
    let home = tempfile::tempdir().unwrap();
    let site = site();
    let (_, broken) = docker_driver(home.path(), "localhost:1/no-such-image:1");
    broken.run(&site).await.unwrap_err();
    assert_eq!(broken.found().await.unwrap()[0].is, Is::Stopped);
    let (_, driver) = docker_driver(home.path(), &setting("HOSTING_TEST_IMAGE"));
    let kept = driver.keep(&site, now()).await;
    let left = driver.found().await.unwrap();
    remove(&site);
    assert_eq!((kept, left), (Ok(false), vec![]));
}

/// The program's own folder is lost, and the site is still there. It must not get a new key, or be taken for gone.
#[tokio::test]
#[ignore = "needs Docker and the image of the server"]
async fn docker_does_not_lose_the_sites_with_the_folder() {
    let home = tempfile::tempdir().unwrap();
    let site = site();
    let (folder, driver) = docker_driver(home.path(), &setting("HOSTING_TEST_IMAGE"));
    driver.run(&site).await.unwrap();
    std::fs::remove_dir_all(home.path().join(site.id.to_string())).unwrap();
    let running = driver.found().await.unwrap();
    let again = driver.run(&site).await;
    let deleted = driver.keep(&site, now()).await;
    let key = folder.key(site.id);
    driver.stop(&site).await.unwrap();
    let stopped = driver.found().await.unwrap();
    // Another program on this computer has its own folder, and nothing to do with it.
    let elsewhere = tempfile::tempdir().unwrap();
    let (_, other) = docker_driver(elsewhere.path(), "none");
    let others = other.found().await.unwrap();
    remove(&site);
    for (found, is) in [(running, true), (stopped, false)] {
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].site, site);
        assert!(
            matches!(found[0].is, Is::Unclear { runs, .. } if runs == is),
            "{found:?}"
        );
    }
    again.unwrap_err();
    deleted.unwrap_err();
    key.unwrap_err();
    assert_eq!(others, []);
}

/// It answered, but the program was stopped before it wrote that down. What somebody wrote since is still backed up.
#[tokio::test]
#[ignore = "needs Docker and the image of the server"]
async fn docker_backs_up_a_site_whose_first_start_was_not_written_down() {
    let home = tempfile::tempdir().unwrap();
    let site = site();
    let (folder, driver) = docker_driver(home.path(), &setting("HOSTING_TEST_IMAGE"));
    driver.run(&site).await.unwrap();
    let mut card = folder.open(site.id).unwrap();
    card.has_started = false;
    folder.save(site.id, &card).unwrap();
    let kept = driver.keep(&site, now()).await;
    // An old copy of the card, from when the site was still there: it isn't started empty.
    let mut old = folder.open(site.id).unwrap();
    old.has_started = true;
    old.kept_since = None;
    folder.save(site.id, &old).unwrap();
    let found = driver.found().await.unwrap();
    remove(&site);
    assert_eq!(kept, Ok(true));
    assert!(matches!(found[0].is, Is::Unclear { runs: false, .. }), "{found:?}");
}
