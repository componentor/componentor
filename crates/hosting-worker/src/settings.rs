//! The program's settings, all from its environment. Nothing in them comes from the control plane.

use std::collections::BTreeMap;
use std::env;
use std::path::PathBuf;

use componentor_hosting_wire::Key;
use reqwest::Url;

use crate::folder::Folder;
use crate::keeper::Limits;
use crate::{Result, Site, Trouble, While as _};

/// What every site gets, whichever driver makes it.
#[derive(Debug, Clone)]
pub struct Template {
    /// The only image that is ever run.
    pub image: String,
    /// The address of a site, with `{name}` in it, and `{port}` for sites on a developer's computer.
    pub address: String,
    /// Where people sign in to a site: the control plane as browsers reach it.
    pub sign_in_from: String,
    /// The control plane as sites reach it, when that is another address.
    pub sign_in_asks: Option<String>,
    /// Whom the site believes about who a visitor is.
    pub trusted_proxies: String,
    /// How much all the pictures of a site may take together. The rest of its disk space is for its database, and for the
    /// copies of that which it makes before an upgrade.
    pub picture_megabytes: u32,
}

impl Template {
    #[must_use]
    pub fn address_of(&self, site: &Site, port: Option<u16>) -> String {
        let address = self.address.replace("{name}", &site.name);
        port.map_or(address.clone(), |port| address.replace("{port}", &port.to_string()))
    }

    /// A site's settings, without its key, in a fixed order.
    #[must_use]
    pub fn settings_of(&self, site: &Site, port: Option<u16>) -> Vec<(&'static str, String)> {
        let mut settings = vec![
            ("APP_URL", self.address_of(site, port)),
            // We count these sites ourselves.
            ("COMPONENTOR_CONTACT", "off".to_owned()),
            ("TRUSTED_PROXIES", self.trusted_proxies.clone()),
            ("PICTURE_TOTAL_MAX_MEGABYTES", self.picture_megabytes.to_string()),
            ("SIGN_IN_FROM", self.sign_in_from.clone()),
            ("SIGN_IN_SITE", site.id.to_string()),
        ];
        settings.extend(self.sign_in_asks.clone().map(|asks| ("SIGN_IN_ASKS", asks)));
        settings
    }
}

#[derive(Debug, Clone)]
pub enum With {
    /// On this computer. For developers and tests.
    Docker,
    Kubernetes(ForKubernetes),
}

#[derive(Debug, Clone)]
pub struct ForKubernetes {
    pub namespace: String,
    /// The disk space with [`Settings::folder`] in it, which the site's own program writes its backup to.
    pub backups_claim: String,
    pub storage_class: Option<String>,
    /// How much disk space each site gets, such as `10Gi`. Not every kind of storage holds a site to it.
    pub disk: String,
    pub ingress_class: Option<String>,
    pub ingress_annotations: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub asks: Url,
    pub key: Key,
    pub folder: PathBuf,
    pub limits: Limits,
    pub template: Template,
    pub with: With,
}

/// The program's own folder, for a word that needs no other setting.
pub fn folder_from_environment() -> Result<Folder> {
    let folder = env::var("HOSTING_FOLDER").when("the setting HOSTING_FOLDER")?;
    Ok(Folder::new(folder.into()))
}

impl Settings {
    pub fn from_environment() -> Result<Self> {
        Self::from(|name| env::var(name).ok().filter(|value| !value.trim().is_empty()))
    }

    fn from(get: impl Fn(&str) -> Option<String>) -> Result<Self> {
        let need = |name: &str| get(name).ok_or_else(|| Trouble(format!("the setting {name} is missing")));
        let count = |name: &str, or: u32| {
            get(name).map_or(Ok(or), |value| {
                value.trim().parse().when(format_args!("the setting {name}"))
            })
        };
        let with = need("HOSTING_WITH")?;
        let is_docker = with == "docker";
        let template = Template {
            image: need("HOSTING_IMAGE")?,
            address: get("HOSTING_SITE_ADDRESS").unwrap_or_else(|| "https://{name}.componentor.app".into()),
            sign_in_from: get("HOSTING_SIGN_IN_FROM").unwrap_or_else(|| "https://componentor.com".into()),
            sign_in_asks: get("HOSTING_SIGN_IN_ASKS"),
            trusted_proxies: get("HOSTING_TRUSTED_PROXIES").unwrap_or_else(|| {
                // The word stands for whoever forwards the port of a container.
                if is_docker { "gateway" } else { "" }.to_owned()
            }),
            picture_megabytes: count("HOSTING_PICTURE_MEGABYTES", 5000)?,
        };
        if !(template.address.contains("{name}") || template.address.contains("{port}")) {
            return Err(Trouble(
                "HOSTING_SITE_ADDRESS needs {name} or {port}, or all sites get one address".into(),
            ));
        }
        let with = match with.as_str() {
            "docker" => With::Docker,
            "kubernetes" => With::Kubernetes(ForKubernetes {
                namespace: need("HOSTING_NAMESPACE")?,
                backups_claim: need("HOSTING_BACKUPS_CLAIM")?,
                storage_class: get("HOSTING_STORAGE_CLASS"),
                disk: get("HOSTING_DISK").unwrap_or_else(|| "10Gi".into()),
                ingress_class: get("HOSTING_INGRESS_CLASS"),
                ingress_annotations: get("HOSTING_INGRESS_ANNOTATIONS").map_or_else(
                    || Ok(BTreeMap::new()),
                    |text| serde_json::from_str(&text).when("the setting HOSTING_INGRESS_ANNOTATIONS"),
                )?,
            }),
            _ => return Err(Trouble("HOSTING_WITH must be docker or kubernetes".into())),
        };
        Ok(Self {
            asks: need("HOSTING_ASKS")?.parse().when("the setting HOSTING_ASKS")?,
            key: need("HOSTING_KEY")?.parse().when("the setting HOSTING_KEY")?,
            folder: need("HOSTING_FOLDER")?.into(),
            limits: Limits {
                most_sites: count("HOSTING_MOST_SITES", 5)? as usize,
                deletes_in_an_hour: count("HOSTING_DELETES_IN_AN_HOUR", 10)? as usize,
            },
            template,
            with,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: [(&str, &str); 7] = [
        ("HOSTING_WITH", "kubernetes"),
        ("HOSTING_IMAGE", "registry.example/site:1"),
        ("HOSTING_NAMESPACE", "sites"),
        ("HOSTING_BACKUPS_CLAIM", "backups"),
        ("HOSTING_ASKS", "https://main.example"),
        (
            "HOSTING_KEY",
            "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
        ),
        ("HOSTING_FOLDER", "/backups"),
    ];

    fn read(change: Option<(&str, &str)>) -> Result<Settings> {
        let mut all: BTreeMap<_, _> = GOOD.into();
        all.extend(change);
        Settings::from(|name| {
            all.get(name)
                .map(|value| (*value).to_owned())
                .filter(|value| !value.is_empty())
        })
    }

    #[test]
    fn each_setting_that_is_needed_is_asked_for_by_name() {
        assert_eq!(read(None).unwrap().limits.most_sites, 5);
        for (name, _) in GOOD {
            assert!(read(Some((name, ""))).unwrap_err().0.contains(name), "{name}");
        }
        for wrong in [
            ("HOSTING_WITH", "ssh"),
            ("HOSTING_KEY", "short"),
            ("HOSTING_MOST_SITES", "many"),
            ("HOSTING_SITE_ADDRESS", "https://one.example"),
            ("HOSTING_INGRESS_ANNOTATIONS", "{"),
        ] {
            assert!(read(Some(wrong)).unwrap_err().0.contains(wrong.0), "{wrong:?}");
        }
        assert!(!format!("{:?}", read(None).unwrap()).contains("0001020304"));
    }

    #[test]
    fn a_site_gets_its_own_address() {
        let site = Site {
            id: crate::Uuid::from_u128(1),
            name: "bakery".into(),
        };
        let mut template = read(None).unwrap().template;
        assert_eq!(template.address_of(&site, None), "https://bakery.componentor.app");
        assert!(
            template
                .settings_of(&site, None)
                .contains(&("PICTURE_TOTAL_MAX_MEGABYTES", "5000".into()))
        );
        template.address = "http://localhost:{port}".into();
        assert_eq!(template.address_of(&site, Some(8123)), "http://localhost:8123");
    }
}
