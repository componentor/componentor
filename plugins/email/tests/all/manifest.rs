//! `plugin.json` tells an administrator what the plugin may do and what to choose. It must be true.

use componentor_email::{Kind, Settings, Suppliers};
use serde_json::Value;

use crate::{open, values};

fn manifest() -> Value {
    serde_json::from_str(include_str!("../../plugin.json")).unwrap()
}

#[test]
fn it_has_every_setting_and_may_reach_every_host_of_its_suppliers() {
    let manifest = manifest();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    // The oldest version it runs in. It uses nothing newer, so it goes on when a site goes back to that one.
    assert_eq!(manifest["componentor"], "0.6.0");
    let settings = manifest["settings"].as_array().unwrap();
    let setting = |key: &str| settings.iter().find(|one| one["key"] == *key);
    let suppliers = Suppliers::ours();
    let offered = setting("supplier").unwrap()["choices"].as_array().unwrap();
    for supplier in offered.iter().map(|choice| choice["value"].as_str().unwrap()) {
        let known = suppliers.iter().find(|one| one.slug() == supplier).unwrap().settings();
        for one in known {
            let written = setting(&format!("{supplier}_{}", one.key));
            let written = written.unwrap_or_else(|| panic!("{supplier} has no {}", one.key));
            assert_eq!(written["when"]["supplier"], supplier);
            assert_eq!(written["kind"] == "secret", one.kind == Kind::Secret, "{}", one.key);
            assert_eq!(written["required"] == true, one.required, "{}", one.key);
            if let Kind::Choice(all) = one.kind {
                let mut choices = written["choices"].as_array().unwrap().iter();
                assert!(choices.all(|choice| all.contains(&choice["value"].as_str().unwrap())));
            }
        }
    }
    let permissions = manifest["permissions"].as_array().unwrap();
    for host in ["api.sendgrid.com", "api.eu.sendgrid.com"] {
        let settings = [("key", "a"), ("host", host)];
        assert!(open("sendgrid", &settings, false, None).is_ok());
        let supplier = suppliers.iter().find(|one| one.slug() == "sendgrid").unwrap();
        let checked = Settings::check(supplier.settings(), &values(&settings)).unwrap();
        for host in supplier.hosts(&checked) {
            let permission = format!("network:{}", host.name);
            assert!(host.port == 443 && permissions.contains(&permission.into()), "{host:?}");
        }
    }
    assert!(permissions.contains(&"mail-server:smtp_host".into()));
    assert_eq!(permissions.len(), 3);
}

#[test]
fn it_has_no_way_to_the_app_or_its_database() {
    let cargo = include_str!("../../Cargo.toml");
    let (_, dependencies) = cargo.split_once("\n[dependencies]\n").unwrap();
    let (dependencies, _) = dependencies.split_once("\n[dev-dependencies]\n").unwrap();
    for line in dependencies.lines() {
        let name = line.split([' ', '.']).next().unwrap();
        let is_ours = name.starts_with("componentor") && name != "componentor-plugin-sdk";
        assert!(!is_ours && !name.contains("laravel") && !name.contains("sql"), "{name}");
    }
}
