//! Sites on a cluster, each with a Deployment, a volume, a Secret, a Service and an Ingress of its own.
//!
//! This talks to the cluster's own web address with the rights that the cluster gave this program. They should reach
//! only one namespace that has nothing else in it. It never runs anything inside a container that is there, never
//! reads a Secret back, and so needs no rights for either.
//!
//! What to do with the disk space of backups: this program and the backups of all sites share one volume, with a folder
//! for each site. A site's own program only ever sees the part of that with its own backup.

use std::path::PathBuf;
use std::time::Duration;

use reqwest::{Certificate, Client, Method, StatusCode, redirect};
use serde_json::{Value, json};
use tokio::time::{sleep, timeout};

use crate::folder::{BACKUP, Card, Folder};
use crate::parts::{self, Parts};
use crate::settings::{ForKubernetes, Template};
use crate::{Driver, Found, HasBackup, Result, Site, Trouble, Uuid, While as _, lost};

const IN_TIME: Duration = Duration::from_secs(120);
const FOR_BACKUPS: Duration = Duration::from_secs(3600);
const FOR_A_TRY: Duration = Duration::from_secs(300);

/// Everything we make has this label, and nothing without it is ever touched.
const OURS: &str = "componentor.com/hosted-site";
/// The name of the site, for whoever looks, and for this program if it has lost its folder.
const NAME: &str = "componentor.com/name";
/// What a pod is for: `site` or `backup`. The network rules tell them apart by this.
const PART: &str = "componentor.com/part";

/// What the image runs as.
const USER: u32 = 65532;

/// The cluster's own web address, and how it knows us.
#[derive(Debug)]
pub struct Cluster {
    client: Client,
    address: String,
    /// With the file `token`, which the cluster renews now and then.
    credentials: PathBuf,
}

impl Cluster {
    /// The cluster that this program runs in.
    pub fn around_us() -> Result<Self> {
        let get = |name: &str| std::env::var(name).when(format_args!("{name}: is this a cluster?"));
        let host = get("KUBERNETES_SERVICE_HOST")?;
        // An IPv6 address needs brackets.
        let host = if host.contains(':') { format!("[{host}]") } else { host };
        let address = format!("https://{host}:{}", get("KUBERNETES_SERVICE_PORT")?);
        Self::at(address, "/var/run/secrets/kubernetes.io/serviceaccount".into())
    }

    /// The cluster at an address, with the files `token` and `ca.crt` in a folder.
    pub fn at(address: String, credentials: PathBuf) -> Result<Self> {
        let doing = "the certificate of the cluster";
        let certificates = std::fs::read(credentials.join("ca.crt")).when(doing)?;
        let client = Client::builder()
            .tls_certs_only(Certificate::from_pem_bundle(&certificates).when(doing)?)
            .redirect(redirect::Policy::none())
            .no_proxy()
            .timeout(Duration::from_secs(30))
            .build()
            .when(doing)?;
        Ok(Self {
            client,
            address,
            credentials,
        })
    }

    async fn call(&self, method: Method, path: &str, body: Option<Value>) -> Result<(StatusCode, Value)> {
        let doing = format!("{method} {path}");
        let token = std::fs::read_to_string(self.credentials.join("token")).when("the token of the cluster")?;
        let is_apply = method == Method::PATCH;
        let mut request = self
            .client
            .request(method, format!("{}{path}", self.address))
            .bearer_auth(token.trim());
        if let Some(body) = body {
            // Any JSON is YAML too.
            let kind = if is_apply {
                "application/apply-patch+yaml"
            } else {
                "application/json"
            };
            request = request.header("content-type", kind).body(body.to_string());
        }
        let response = request.send().await.when(&doing)?;
        let status = response.status();
        let text = response.bytes().await.when(&doing)?;
        Ok((status, serde_json::from_slice(&text).unwrap_or(Value::Null)))
    }
}

/// The kinds of things a site is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Secret,
    Volume,
    Deployment,
    Service,
    Ingress,
    Job,
}

impl Kind {
    /// The version and the name in web addresses.
    const fn path(self) -> (&'static str, &'static str) {
        match self {
            Self::Secret => ("api/v1", "secrets"),
            Self::Volume => ("api/v1", "persistentvolumeclaims"),
            Self::Service => ("api/v1", "services"),
            Self::Deployment => ("apis/apps/v1", "deployments"),
            Self::Ingress => ("apis/networking.k8s.io/v1", "ingresses"),
            Self::Job => ("apis/batch/v1", "jobs"),
        }
    }
}

/// What a backup container does.
#[derive(Debug, Clone, Copy)]
enum Work {
    /// Back the site up, and then restore that into an empty place to see that all of it is there.
    BackUp,
    Restore,
}

#[derive(Debug)]
pub struct Kubernetes {
    cluster: Cluster,
    folder: Folder,
    template: Template,
    with: ForKubernetes,
}

impl Kubernetes {
    #[must_use]
    pub const fn new(cluster: Cluster, folder: Folder, template: Template, with: ForKubernetes) -> Self {
        Self {
            cluster,
            folder,
            template,
            with,
        }
    }

    fn name(id: Uuid) -> String {
        format!("site-{id}")
    }

    fn all(&self, kind: Kind) -> String {
        let (version, plural) = kind.path();
        format!("/{version}/namespaces/{}/{plural}", self.with.namespace)
    }

    /// Make it, or bring it to what it should be.
    async fn apply(&self, kind: Kind, thing: Value) -> Result<()> {
        let name = thing["metadata"]["name"].as_str().expect("each template has a name");
        let path = format!("{}/{name}?fieldManager=componentor-hosting&force=true", self.all(kind));
        let doing = format!("making the {kind:?}");
        let (status, answer) = self.cluster.call(Method::PATCH, &path, Some(thing)).await?;
        succeeded(&doing, status, &answer)
    }

    async fn delete(&self, kind: Kind, name: &str) -> Result<()> {
        let path = format!("{}/{name}", self.all(kind));
        let how = json!({ "propagationPolicy": "Foreground" });
        let (status, answer) = self.cluster.call(Method::DELETE, &path, Some(how)).await?;
        if status == StatusCode::NOT_FOUND {
            return Ok(());
        }
        succeeded(&format!("deleting the {kind:?}"), status, &answer)
    }

    async fn get(&self, kind: Kind, name: &str) -> Result<Option<Value>> {
        let (status, answer) = self
            .cluster
            .call(Method::GET, &format!("{}/{name}", self.all(kind)), None)
            .await?;
        if status == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        succeeded(&format!("looking at the {kind:?}"), status, &answer)?;
        Ok(Some(answer))
    }

    /// All of ours of one kind. Never for a Secret, which we have no right to read.
    async fn list(&self, kind: Kind) -> Result<Vec<Value>> {
        let path = format!("{}?labelSelector={}", self.all(kind), OURS.replace('/', "%2F"));
        let (status, mut answer) = self.cluster.call(Method::GET, &path, None).await?;
        succeeded("looking at the sites", status, &answer)?;
        match answer["items"].take() {
            Value::Array(items) => Ok(items),
            _ => Err(Trouble(
                "looking at the sites: the cluster answered something else".into(),
            )),
        }
    }

    async fn delete_and_wait(&self, kind: Kind, name: &str) -> Result<()> {
        self.delete(kind, name).await?;
        until(IN_TIME, &format!("waiting for the {kind:?} to go"), async || {
            Ok(self.get(kind, name).await?.is_none().then_some(()))
        })
        .await
    }

    fn metadata(&self, site: &Site, name: &str) -> Value {
        json!({
            "name": name,
            "namespace": self.with.namespace,
            "labels": { OURS: site.id.to_string() },
            "annotations": { NAME: site.name },
        })
    }

    /// The Secret, also for a site that only comes back.
    async fn apply_key_and_volume(&self, site: &Site) -> Result<()> {
        let name = Self::name(site.id);
        let secret = json!({
            "apiVersion": "v1",
            "kind": "Secret",
            "metadata": self.metadata(site, &name),
            "stringData": { "APP_KEY": self.folder.key(site.id)? },
        });
        self.apply(Kind::Secret, secret).await?;
        let mut volume = json!({
            "apiVersion": "v1",
            "kind": "PersistentVolumeClaim",
            "metadata": self.metadata(site, &name),
            "spec": {
                "accessModes": ["ReadWriteOnce"],
                "resources": { "requests": { "storage": self.with.disk } },
            },
        });
        if let Some(class) = &self.with.storage_class {
            volume["spec"]["storageClassName"] = json!(class);
        }
        self.apply(Kind::Volume, volume).await
    }

    /// A container with our image. `works_on` is the volume that is its site.
    fn container(&self, site: &Site, image: &str, name: &str, words: &[&str], works_on: &str) -> Value {
        let mut env: Vec<Value> = self
            .template
            .settings_of(site, None)
            .into_iter()
            .map(|(name, value)| json!({ "name": name, "value": value }))
            .collect();
        env.push(json!({
            "name": "APP_KEY",
            "valueFrom": { "secretKeyRef": { "name": Self::name(site.id), "key": "APP_KEY" } },
        }));
        let mut mounts = vec![json!({ "name": works_on, "mountPath": "/app/storage" })];
        // The site itself never sees them.
        if !words.is_empty() {
            mounts.push(json!({
                "name": "backups",
                "mountPath": "/backups",
                "subPath": format!("{}/backups", site.id),
            }));
        }
        json!({
            "name": name,
            "image": image,
            "args": words,
            "env": env,
            "volumeMounts": mounts,
            "resources": {
                "requests": { "cpu": "10m", "memory": "64Mi" },
                "limits": { "cpu": "1", "memory": format!("{}Mi", self.template.memory_megabytes) },
            },
            "securityContext": {
                "allowPrivilegeEscalation": false,
                "readOnlyRootFilesystem": true,
                "capabilities": { "drop": ["ALL"] },
            },
        })
    }

    /// The pod around it, without any rights of its own.
    fn pod(site: &Site, part: &str, containers: Value) -> Value {
        json!({
            "metadata": { "labels": { OURS: site.id.to_string(), PART: part } },
            "spec": {
                "automountServiceAccountToken": false,
                "enableServiceLinks": false,
                "securityContext": {
                    "runAsNonRoot": true,
                    "runAsUser": USER,
                    "runAsGroup": USER,
                    "fsGroup": USER,
                    "fsGroupChangePolicy": "OnRootMismatch",
                    "seccompProfile": { "type": "RuntimeDefault" },
                },
                "containers": containers,
            },
        })
    }

    fn deployment(&self, site: &Site, image: &str, replicas: u8) -> Value {
        let name = Self::name(site.id);
        let mut container = self.container(site, image, "site", &[], "site");
        container["ports"] = json!([{ "name": "http", "containerPort": 8000 }]);
        let up = json!({ "path": "/up", "port": "http" });
        container["startupProbe"] = json!({ "httpGet": up, "periodSeconds": 1, "failureThreshold": 90 });
        container["readinessProbe"] = json!({ "httpGet": up, "periodSeconds": 10 });
        container["livenessProbe"] = json!({ "httpGet": up, "periodSeconds": 30, "timeoutSeconds": 5 });
        let mut pod = Self::pod(site, "site", json!([container]));
        pod["spec"]["volumes"] = json!([{ "name": "site", "persistentVolumeClaim": { "claimName": name } }]);
        json!({
            "apiVersion": "apps/v1",
            "kind": "Deployment",
            "metadata": self.metadata(site, &name),
            "spec": {
                "replicas": replicas,
                "revisionHistoryLimit": 1,
                // Two programs can't share one SQLite database.
                "strategy": { "type": "Recreate" },
                "selector": { "matchLabels": { OURS: site.id.to_string(), PART: "site" } },
                "template": pod,
            },
        })
    }

    fn service(&self, site: &Site) -> Value {
        json!({
            "apiVersion": "v1",
            "kind": "Service",
            "metadata": self.metadata(site, &Self::name(site.id)),
            "spec": {
                "selector": { OURS: site.id.to_string(), PART: "site" },
                "ports": [{ "name": "http", "port": 80, "targetPort": "http" }],
            },
        })
    }

    fn ingress(&self, site: &Site) -> Result<Value> {
        let name = Self::name(site.id);
        let address: reqwest::Url = self
            .template
            .address_of(site, None)
            .parse()
            .when("the address of the site")?;
        let mut metadata = self.metadata(site, &name);
        for (key, value) in &self.with.ingress_annotations {
            metadata["annotations"][key] = json!(value);
        }
        let mut ingress = json!({
            "apiVersion": "networking.k8s.io/v1",
            "kind": "Ingress",
            "metadata": metadata,
            "spec": {
                "rules": [{
                    "host": address.host_str(),
                    "http": { "paths": [{
                        "path": "/",
                        "pathType": "Prefix",
                        "backend": { "service": { "name": name, "port": { "name": "http" } } },
                    }] },
                }],
            },
        });
        if let Some(class) = &self.with.ingress_class {
            ingress["spec"]["ingressClassName"] = json!(class);
        }
        Ok(ingress)
    }

    fn job(&self, site: &Site, image: &str, work: Work) -> Value {
        let backup = format!("/backups/{BACKUP}");
        let words = ["restore", &backup, "--force"];
        let (first, last) = match work {
            Work::BackUp => (
                Some(self.container(site, image, "backup", &["backup", &backup], "site")),
                self.container(site, image, "check", &words, "empty"),
            ),
            Work::Restore => (None, self.container(site, image, "restore", &words, "site")),
        };
        let mut pod = Self::pod(site, "backup", json!([last]));
        pod["spec"]["initContainers"] = first.map_or_else(|| json!([]), |first| json!([first]));
        pod["spec"]["restartPolicy"] = json!("Never");
        pod["spec"]["volumes"] = json!([
            { "name": "site", "persistentVolumeClaim": { "claimName": Self::name(site.id) } },
            { "name": "backups", "persistentVolumeClaim": { "claimName": self.with.backups_claim } },
            { "name": "empty", "emptyDir": { "sizeLimit": self.with.disk } },
        ]);
        json!({
            "apiVersion": "batch/v1",
            "kind": "Job",
            "metadata": self.metadata(site, &Self::job_name(site.id)),
            "spec": {
                "backoffLimit": 0,
                "activeDeadlineSeconds": FOR_BACKUPS.as_secs(),
                "ttlSecondsAfterFinished": 24 * 3600,
                "template": pod,
            },
        })
    }

    /// The image that a site's own things are read and written with.
    fn image<'a>(&'a self, card: &'a Card) -> &'a str {
        card.image.as_deref().unwrap_or(&self.template.image)
    }

    fn job_name(id: Uuid) -> String {
        format!("{}-backup", Self::name(id))
    }

    /// Run a job to its end. One that fails stays for a day, so that somebody can read what it said.
    async fn work(&self, site: &Site, card: &Card, work: Work, in_time: Duration) -> Result<()> {
        let name = Self::job_name(site.id);
        self.delete_and_wait(Kind::Job, &name).await?;
        self.apply(Kind::Job, self.job(site, self.image(card), work)).await?;
        until(in_time, &format!("{work:?}"), async || {
            let job = self.get(Kind::Job, &name).await?.unwrap_or_default();
            let count = |what: &str| job["status"][what].as_u64().unwrap_or(0);
            if count("failed") > 0 {
                return Err(Trouble(format!(
                    "{work:?}: it failed. The log of the job {name} says why"
                )));
            }
            Ok((count("succeeded") > 0).then_some(()))
        })
        .await?;
        self.delete_and_wait(Kind::Job, &name).await
    }

    /// Delete everything but the backup and what is known about the site.
    async fn delete_all(&self, id: Uuid) -> Result<()> {
        let name = Self::name(id);
        self.delete_and_wait(Kind::Job, &Self::job_name(id)).await?;
        for kind in [Kind::Ingress, Kind::Service, Kind::Deployment, Kind::Volume] {
            self.delete_and_wait(kind, &name).await?;
        }
        // It goes at once, and we have no right to look.
        let how = json!({ "propagationPolicy": "Background" });
        let path = format!("{}/{name}", self.all(Kind::Secret));
        let (status, answer) = self.cluster.call(Method::DELETE, &path, Some(how)).await?;
        if status == StatusCode::NOT_FOUND {
            return Ok(());
        }
        succeeded("deleting the Secret", status, &answer)
    }
}

impl Parts for Kubernetes {
    fn folder(&self) -> &Folder {
        &self.folder
    }

    fn newest(&self) -> &str {
        &self.template.image
    }

    async fn halt(&self, site: &Site) -> Result<()> {
        let Some(deployment) = self.get(Kind::Deployment, &Self::name(site.id)).await? else {
            return Ok(());
        };
        // The same image as it had, also when its card can't be read.
        let image = deployment["spec"]["template"]["spec"]["containers"][0]["image"].as_str();
        let image = image.unwrap_or(&self.template.image);
        self.apply(Kind::Deployment, self.deployment(site, image, 0)).await?;
        let pods = format!(
            "/api/v1/namespaces/{}/pods?labelSelector={}%3D{}",
            self.with.namespace,
            OURS.replace('/', "%2F"),
            site.id
        );
        // Until the last one is really gone, so that nothing is written after the backup.
        until(IN_TIME, "waiting for the site to stop", async || {
            let (status, answer) = self.cluster.call(Method::GET, &pods, None).await?;
            succeeded("looking at the pods", status, &answer)?;
            let left = answer["items"].as_array().into_iter().flatten();
            let is_site = |pod: &&Value| pod["metadata"]["labels"][PART] == "site";
            Ok((left.filter(is_site).count() == 0).then_some(()))
        })
        .await
    }

    async fn back_up(&self, site: &Site, card: &Card) -> Result<()> {
        // One that never answered can be one whose image can't even be pulled, so nobody waits long for that.
        let in_time = if card.has_started { FOR_BACKUPS } else { FOR_A_TRY };
        self.work(site, card, Work::BackUp, in_time).await?;
        let doing = "looking at the backup";
        match std::fs::metadata(self.folder.backup(site.id)).when(doing)?.len() {
            0 => Err(Trouble("the backup is empty".into())),
            _ => Ok(()),
        }
    }

    async fn put_back(&self, site: &Site, card: &Card) -> Result<()> {
        self.delete_all(site.id).await?;
        self.apply_key_and_volume(site).await?;
        self.work(site, card, Work::Restore, FOR_BACKUPS).await
    }

    async fn start(&self, site: &Site, card: &Card, in_time: Duration) -> Result<()> {
        self.apply_key_and_volume(site).await?;
        self.apply(Kind::Deployment, self.deployment(site, self.image(card), 1))
            .await?;
        self.apply(Kind::Service, self.service(site)).await?;
        self.apply(Kind::Ingress, self.ingress(site)?).await?;
        until(in_time, "waiting for the site to answer", async || {
            let one = self
                .get(Kind::Deployment, &Self::name(site.id))
                .await?
                .unwrap_or_default();
            let status = &one["status"];
            let is_seen = status["observedGeneration"] == one["metadata"]["generation"];
            Ok((is_seen && status["updatedReplicas"] == 1 && status["availableReplicas"] == 1).then_some(()))
        })
        .await
    }
}

impl Driver for Kubernetes {
    async fn found(&self) -> Result<Vec<Found>> {
        let deployments = self.list(Kind::Deployment).await?;
        let runs = |id: Uuid| {
            let name = Self::name(id);
            let one = deployments.iter().find(|one| one["metadata"]["name"] == name.as_str());
            one.is_some_and(|one| one["spec"]["replicas"] == 1 && one["status"]["availableReplicas"] == 1)
        };
        let volumes = self.list(Kind::Volume).await?;
        let has_volume = |id: Uuid| {
            let name = Self::name(id);
            volumes.iter().any(|one| one["metadata"]["name"] == name.as_str())
        };
        let mut found = Vec::new();
        for (id, mut card) in self.folder.all()? {
            if let Ok(card) = &mut card
                && runs(id)
                && !card.has_started
            {
                // It answered when nobody waited any more, or this program was stopped just then.
                card.has_started = true;
                self.folder.save(id, card)?;
            }
            let mut one = Found::from_card(id, card, &self.template.image, has_volume(id), runs(id));
            one.about.is_to_restore = self.folder.is_to_restore(id)?;
            one.about.is_older &= !self.folder.is_refused_for(id, &self.template.image)?;
            found.push(one);
        }
        // A site's volume is the site. The folder can be lost, or older than the sites.
        for thing in volumes.iter().chain(&deployments) {
            let label = thing["metadata"]["labels"][OURS].as_str();
            let Some(id) = label.and_then(|id| id.parse::<Uuid>().ok()) else {
                continue;
            };
            if found.iter().all(|one| one.site.id != id) {
                let name = thing["metadata"]["annotations"][NAME].as_str().unwrap_or_default();
                found.push(Found::lost(id, name, runs(id)));
            }
        }
        Ok(found)
    }

    async fn run(&self, site: &Site) -> Result<()> {
        let mut card = match self.folder.card(site.id)? {
            Some(card) => card,
            None if self.get(Kind::Volume, &Self::name(site.id)).await?.is_some() => return Err(lost()),
            None => self.folder.begin(site)?,
        };
        if !card.has_started || card.image.is_none() {
            card.image = Some(self.template.image.clone());
            self.folder.save(site.id, &card)?;
        }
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
        self.folder.clear_backups(site.id)?;
        if let Err(trouble) = self.back_up(site, &card).await {
            // Half a backup is worth nothing, and takes room that others need.
            self.folder.clear_backups(site.id)?;
            if card.has_started {
                return Err(trouble);
            }
            // There's nothing in it that can be backed up.
            self.erase(site).await?;
            return Ok(false);
        }
        // From here on, the backup is the site.
        card.kept_since = Some(now);
        // The last one is copied, too.
        card.backed_up_at = None;
        self.folder.save(site.id, &card)?;
        self.delete_all(site.id).await?;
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
        self.delete_all(site.id).await?;
        self.folder.forget(site.id)
    }
}

fn succeeded(doing: &str, status: StatusCode, answer: &Value) -> Result<()> {
    if status.is_success() {
        return Ok(());
    }
    let why = answer["message"].as_str().unwrap_or_default();
    Err(Trouble(format!(
        "{doing}: the cluster answered {}. {why}",
        status.as_u16()
    )))
}

/// Look every second until it gives something.
async fn until(in_time: Duration, doing: &str, look: impl AsyncFn() -> Result<Option<()>>) -> Result<()> {
    let looking = async {
        loop {
            if look().await?.is_some() {
                return Ok(());
            }
            sleep(Duration::from_secs(1)).await;
        }
    };
    timeout(in_time, looking).await.when(doing)?
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn driver() -> Kubernetes {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let cluster = Cluster {
            client: Client::new(),
            address: String::new(),
            credentials: PathBuf::new(),
        };
        let template = Template {
            image: "image".into(),
            address: "https://{name}.sites.example".into(),
            sign_in_from: "https://main.example".into(),
            sign_in_asks: None,
            trusted_proxies: String::new(),
            picture_megabytes: 1000,
            memory_megabytes: 512,
        };
        let with = ForKubernetes {
            namespace: "sites".into(),
            backups_claim: "backups".into(),
            storage_class: None,
            disk: "2Gi".into(),
            ingress_class: Some("example".into()),
            ingress_annotations: BTreeMap::from([("example.com/a".into(), "b".into())]),
        };
        Kubernetes::new(cluster, Folder::new(PathBuf::new()), template, with)
    }

    /// `tests/cluster.yaml` refuses anything else, but only a cluster can say that.
    #[test]
    fn a_site_never_sees_the_backups_and_nothing_can_fill_the_servers_own_disk() {
        let (driver, site) = (
            driver(),
            Site {
                id: Uuid::from_u128(5),
                name: "bakery".into(),
            },
        );
        let deployment = driver.deployment(&site, "image", 1);
        assert!(!deployment.to_string().contains("backups"), "{deployment}");
        for work in [Work::BackUp, Work::Restore] {
            let pod = &driver.job(&site, "image", work)["spec"]["template"]["spec"];
            for volume in pod["volumes"].as_array().unwrap() {
                let is_backups = volume["persistentVolumeClaim"]["claimName"] == "backups";
                assert_eq!(is_backups, volume["name"] == "backups");
                assert!(volume["emptyDir"].is_null() || volume["emptyDir"]["sizeLimit"] == "2Gi");
            }
            let containers = pod["containers"].as_array().unwrap().iter();
            for one in containers.chain(pod["initContainers"].as_array().unwrap()) {
                let mounts = one["volumeMounts"].as_array().unwrap();
                let backups = mounts.iter().find(|mount| mount["name"] == "backups").unwrap();
                assert_eq!(backups["subPath"], format!("{}/backups", site.id));
            }
        }
    }
}
