//! Sites on this computer, with the `docker` program. For developers and tests: there's no limit for the disk space of
//! a site, and sites can reach each other.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;
use tokio::time::{sleep, timeout};

use crate::folder::{BACKUP, Card, Folder};
use crate::parts::{self, Parts};
use crate::settings::Template;
use crate::{Driver, Found, HasBackup, Result, Site, Trouble, Uuid, While as _, lost};

/// How long anything but a backup may take.
const IN_TIME: Duration = Duration::from_secs(60);
const FOR_BACKUPS: Duration = Duration::from_secs(600);

/// Every container and volume of ours starts with this. Nothing else is ever touched.
const PREFIX: &str = "componentor-site-";
/// Which program's folder a site belongs to, because there can be several on one computer.
const FOLDER: &str = "com.componentor.hosting-folder";
/// The name of the site.
const NAME: &str = "com.componentor.site-name";

/// A container or a volume of a site.
struct Thing {
    id: Uuid,
    name: String,
    folder: String,
    runs: bool,
}

/// What every site runs with, whatever it is for.
const FENCES: [&str; 9] = [
    "--read-only",
    "--cap-drop=ALL",
    "--security-opt=no-new-privileges",
    "--user=65532:65532",
    "--cpus=1",
    "--pids-limit=256",
    "--log-opt=max-size=10m",
    "--log-opt=max-file=2",
    "--log-driver=json-file",
];

#[derive(Debug, Clone)]
pub struct Docker {
    folder: Folder,
    template: Template,
}

impl Docker {
    #[must_use]
    pub const fn new(folder: Folder, template: Template) -> Self {
        Self { folder, template }
    }

    fn name(id: Uuid) -> String {
        format!("{PREFIX}{id}")
    }

    /// Where the backup is tried out before the site is deleted.
    fn check(id: Uuid) -> String {
        format!("{PREFIX}{id}-check")
    }

    async fn is_there(kind: &str, name: &str) -> Result<bool> {
        let filter = format!("name=^{name}$");
        // The names of containers begin with a slash there.
        let filter = if kind == "container" {
            format!("name=^/{name}$")
        } else {
            filter
        };
        let mut call = docker([kind, "ls", "--quiet", "--filter", &filter]);
        if kind == "container" {
            call.arg("--all");
        }
        Ok(!run(call, IN_TIME).await?.trim().is_empty())
    }

    async fn remove(name: &str) -> Result<()> {
        if Self::is_there("container", name).await? {
            run(docker(["container", "rm", "--force", name]), IN_TIME).await?;
        }
        if Self::is_there("volume", name).await? {
            run(docker(["volume", "rm", name]), IN_TIME).await?;
        }
        Ok(())
    }

    /// A container of a site, with what all of them have. Only its key goes through the environment, so that nobody
    /// reads it in the list of programs.
    fn container(&self, site: &Site, card: &Card, volume: &str, how: &[&str]) -> Result<Command> {
        let mut call = docker(["container", "run"]);
        call.args(how).args(FENCES).args(self.labels(site));
        for limit in ["--memory", "--memory-swap"] {
            call.arg(format!("{limit}={}m", self.template.memory_megabytes));
        }
        call.arg(format!("--volume={volume}:/app/storage"));
        call.args(["--env=APP_KEY"]).env("APP_KEY", self.folder.key(site.id)?);
        for (name, value) in self.template.settings_of(site, card.port) {
            call.arg(format!("--env={name}={value}"));
        }
        Ok(call)
    }

    fn labels(&self, site: &Site) -> [String; 2] {
        [
            format!("--label={FOLDER}={}", self.folder.path().display()),
            format!("--label={NAME}={}", site.name),
        ]
    }

    async fn make_volume(&self, site: &Site, volume: &str) -> Result<()> {
        let mut call = docker(["volume", "create"]);
        call.args(self.labels(site)).arg(volume);
        run(call, IN_TIME).await.map(drop)
    }

    /// Every container or volume that is a site, also those of other programs like this one.
    async fn things(kind: &str) -> Result<Vec<Thing>> {
        let is_container = kind == "container";
        let state = if is_container { "{{.State}}" } else { "" };
        let format = format!(
            "--format={{{{.Name{0}}}}}\t{state}\t{{{{.Label \"{FOLDER}\"}}}}\t{{{{.Label \"{NAME}\"}}}}",
            if is_container { "s" } else { "" }
        );
        let filter = format!("--filter=name={PREFIX}");
        let mut call = docker([kind, "ls", &format, &filter]);
        if is_container {
            call.arg("--all");
        }
        let said = run(call, IN_TIME).await?;
        let things = said.lines().filter_map(|line| {
            let mut words = line.split('\t');
            // Those that check a backup have more after the ID.
            let id = words.next()?.strip_prefix(PREFIX)?.parse().ok()?;
            let runs = words.next()? == "running";
            let folder = words.next()?.to_owned();
            let name = words.next()?.to_owned();
            Some(Thing { id, name, folder, runs })
        });
        Ok(things.collect())
    }

    /// The image that a site's own things are read and written with.
    fn image<'a>(&'a self, card: &'a Card) -> &'a str {
        card.image.as_deref().unwrap_or(&self.template.image)
    }

    /// Put the backup into a volume. The program checks all of it first.
    async fn restore_into(&self, site: &Site, card: &Card, volume: &str) -> Result<()> {
        self.make_volume(site, volume).await?;
        let mut call = self.container(site, card, volume, &["--rm", "--interactive", "--network=none"])?;
        let backup = std::fs::File::open(self.folder.backup(site.id)).when("opening a backup")?;
        call.args([self.image(card), "restore", "-", "--force"]).stdin(backup);
        run(call, FOR_BACKUPS).await.map(drop)
    }

    /// Make a backup, and restore it into an empty place to see that all of it is there.
    async fn back_up_and_try(&self, site: &Site, card: &Card) -> Result<()> {
        let (name, check) = (Self::name(site.id), Self::check(site.id));
        Self::remove(&check).await?;
        let backups = self.folder.clear_backups(site.id)?;
        let inside = format!("/app/storage/backups/{BACKUP}");
        // This one stays when it's done, because a file can only be copied out of a container that is there.
        let named = format!("--name={check}");
        let mut call = self.container(site, card, &name, &[&named, "--network=none"])?;
        // The last one is still there, because here it was made in the site's own volume.
        call.args([self.image(card), "backup", &inside, "--overwrite"]);
        run(call, FOR_BACKUPS).await?;
        let from = format!("{check}:{inside}");
        let to = backups.join(BACKUP);
        run(docker(["container", "cp", &from, path(&to)?]), FOR_BACKUPS).await?;
        Self::remove(&check).await?;
        self.restore_into(site, card, &check).await
    }
}

impl Parts for Docker {
    fn folder(&self) -> &Folder {
        &self.folder
    }

    fn newest(&self) -> &str {
        &self.template.image
    }

    async fn halt(&self, site: &Site) -> Result<()> {
        if Self::is_there("container", &Self::name(site.id)).await? {
            run(docker(["container", "stop", &Self::name(site.id)]), IN_TIME).await?;
        }
        Ok(())
    }

    async fn back_up(&self, site: &Site, card: &Card) -> Result<()> {
        let made = self.back_up_and_try(site, card).await;
        Self::remove(&Self::check(site.id)).await?;
        made
    }

    async fn put_back(&self, site: &Site, card: &Card) -> Result<()> {
        let name = Self::name(site.id);
        Self::remove(&name).await?;
        self.restore_into(site, card, &name).await
    }

    async fn start(&self, site: &Site, card: &Card, in_time: Duration) -> Result<()> {
        let name = Self::name(site.id);
        let port = card.port.expect("it was chosen before the first start");
        // A new container each time, so that it always has what this program would give it now. The volume stays.
        if Self::is_there("container", &name).await? {
            run(docker(["container", "rm", "--force", &name]), IN_TIME).await?;
        }
        self.make_volume(site, &name).await?;
        let publish = format!("--publish=127.0.0.1:{port}:8000");
        let named = format!("--name={name}");
        // A site can ask the control plane on the same computer. On Linux only this gives it the name.
        let host = "--add-host=host.docker.internal:host-gateway";
        let how = ["--detach", "--restart=unless-stopped", &named, &publish, host];
        let mut call = self.container(site, card, &name, &how)?;
        call.arg(self.image(card));
        run(call, IN_TIME).await?;
        answers(port, in_time).await
    }
}

impl Driver for Docker {
    async fn found(&self) -> Result<Vec<Found>> {
        let containers = Self::things("container").await?;
        let volumes = Self::things("volume").await?;
        let runs = |id: Uuid| containers.iter().any(|one| one.id == id && one.runs);
        let mut found: Vec<Found> = (self.folder.all()?.into_iter())
            .map(|(id, card)| {
                let has_volume = volumes.iter().any(|one| one.id == id);
                Found::from_card(id, card, &self.template.image, has_volume, runs(id))
            })
            .collect();
        for one in &mut found {
            one.about.is_to_restore = self.folder.is_to_restore(one.site.id)?;
            one.about.is_older &= !self.folder.is_refused_for(one.site.id, &self.template.image)?;
        }
        // The folder can be lost, or older than the sites.
        let ours = self.folder.path().display().to_string();
        for thing in volumes.iter().chain(&containers).filter(|thing| thing.folder == ours) {
            if found.iter().all(|one| one.site.id != thing.id) {
                found.push(Found::lost(thing.id, &thing.name, runs(thing.id)));
            }
        }
        Ok(found)
    }

    async fn run(&self, site: &Site) -> Result<()> {
        let name = Self::name(site.id);
        let mut card = match self.folder.card(site.id)? {
            Some(card) => card,
            None if Self::is_there("volume", &name).await? => return Err(lost()),
            None => self.folder.begin(site)?,
        };
        if card.port.is_none() {
            card.port = Some(free_port()?);
        }
        if !card.has_started || card.image.is_none() {
            card.image = Some(self.template.image.clone());
        }
        self.folder.save(site.id, &card)?;
        self.start(site, &card, IN_TIME).await?;
        if !card.has_started {
            card.has_started = true;
            self.folder.save(site.id, &card)?;
        }
        Ok(())
    }

    async fn stop(&self, site: &Site) -> Result<()> {
        self.halt(site).await
    }

    async fn keep(&self, site: &Site, now: i64) -> Result<HasBackup> {
        self.stop(site).await?;
        let mut card = self.folder.open(site.id)?;
        let name = Self::name(site.id);
        if let Err(trouble) = self.back_up(site, &card).await {
            // Half a backup is worth nothing, and takes room that others need.
            self.folder.clear_backups(site.id)?;
            if card.has_started {
                return Err(trouble);
            }
            // It never answered, and there's nothing in it that can be backed up.
            Self::remove(&name).await?;
            self.folder.forget(site.id)?;
            return Ok(false);
        }

        // From here on, the backup is the site.
        card.kept_since = Some(now);
        // The last one is copied, too.
        card.backed_up_at = None;
        self.folder.save(site.id, &card)?;
        Self::remove(&name).await?;
        Ok(true)
    }

    async fn bring_back(&self, site: &Site) -> Result<()> {
        let mut card = self.folder.open(site.id)?;
        self.put_back(site, &card).await?;
        card.kept_since = None;
        self.folder.save(site.id, &card)?;
        self.folder.clear_backups(site.id).map(drop)
    }

    fn is_held(&self) -> Result<bool> {
        self.folder.is_refused(&self.template.image)
    }

    async fn upgrade(&self, site: &Site) -> Result<bool> {
        parts::upgrade(self, site).await
    }

    async fn copy(&self, site: &Site, now: i64) -> Result<()> {
        parts::copy(self, site, now).await
    }

    async fn replace(&self, site: &Site, now: i64) -> Result<()> {
        self.halt(site).await?;
        self.folder.take_restored(site.id, now)
    }

    async fn erase(&self, site: &Site) -> Result<()> {
        Self::remove(&Self::check(site.id)).await?;
        Self::remove(&Self::name(site.id)).await?;
        self.folder.forget(site.id)
    }
}

fn docker<const N: usize>(words: [&str; N]) -> Command {
    let mut call = Command::new("docker");
    call.args(words).stdin(Stdio::null()).kill_on_drop(true);
    call
}

/// Run it, and get what it says.
async fn run(mut call: Command, in_time: Duration) -> Result<String> {
    let words: Vec<_> = call
        .as_std()
        .get_args()
        .take(2)
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    let doing = format!("docker {}", words.join(" "));
    let output = timeout(in_time, call.output()).await.when(&doing)?.when(&doing)?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    // The site's own program says on either what went wrong.
    let said = [output.stderr, output.stdout].concat();
    let said = String::from_utf8_lossy(&said);
    let said: String = said.trim().chars().take(1000).collect();
    Err(Trouble(format!("{doing}: {said}")))
}

fn path(path: &Path) -> Result<&str> {
    path.to_str()
        .ok_or_else(|| Trouble("the program's own folder has a name that isn't text".into()))
}

/// A port that nobody uses at this moment.
fn free_port() -> Result<u16> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").when("looking for a free port")?;
    Ok(listener.local_addr().when("looking for a free port")?.port())
}

/// Wait until the site answers.
async fn answers(port: u16, in_time: Duration) -> Result<()> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .when("asking a site")?;
    let ask = async {
        loop {
            match client.get(format!("http://127.0.0.1:{port}/up")).send().await {
                Ok(response) if response.status().is_success() => return,
                _ => sleep(Duration::from_millis(100)).await,
            }
        }
    };
    timeout(in_time, ask).await.when("waiting for the site to answer")
}
