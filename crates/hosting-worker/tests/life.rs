//! The whole life of a real site. These need the image of the server, so they only run when they're told which:
//!
//! ```text
//! docker build -t componentor-server ../..
//! HOSTING_TEST_IMAGE=componentor-server cargo test --test life -- --ignored docker
//! ```
//!
//! For the one with a cluster, `tests/cluster.sh` starts a cluster of its own and stops it again.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use componentor_hosting_worker::docker::Docker;
use componentor_hosting_worker::folder::Folder;
use componentor_hosting_worker::kubernetes::{Cluster, Kubernetes};
use componentor_hosting_worker::settings::{ForKubernetes, Template};
use componentor_hosting_worker::{Driver, Is, Site, Uuid, now};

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

#[tokio::test]
#[ignore = "needs a cluster, which tests/cluster.sh starts"]
async fn kubernetes() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let folder = Folder::new(PathBuf::from(setting("HOSTING_TEST_FOLDER")));
    folder.begin_here().unwrap();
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
    let driver = Kubernetes::new(cluster, folder.clone(), template("https://{name}.sites.example"), with);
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
    live(&driver, &folder, &site, inside).await;
    let left = kubectl(&[
        "get",
        "all,secret,pvc,ingress",
        "-l",
        "componentor.com/hosted-site",
        "-o",
        "name",
    ]);
    assert_eq!(left, "");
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
