//! `plugin.json` tells an administrator what the plugin may do. It must be true.

use componentor_email::{Host, Settings, Suppliers};
use serde_json::Value;

use crate::{open, values};

fn manifest() -> Value {
    serde_json::from_str(include_str!("../../plugin.json")).unwrap()
}

#[test]
fn it_names_every_supplier_and_its_hosts() {
    let manifest = manifest();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    let named = manifest["permissions"]["network"]["suppliers"].as_object().unwrap();
    let suppliers = Suppliers::ours();
    assert_eq!(named.len(), suppliers.iter().count());

    let smtp = [("host", "mail.example.com"), ("port", "587")];
    for (slug, settings) in [
        ("sendgrid", vec![("key", "a")]),
        ("sendgrid", vec![("key", "a"), ("host", "api.eu.sendgrid.com")]),
        ("smtp", smtp.to_vec()),
        ("log", vec![]),
    ] {
        assert!(open(slug, &settings, false, None).is_ok());
        let supplier = suppliers.iter().find(|supplier| supplier.slug() == slug).unwrap();
        let checked = Settings::check(supplier.settings(), &values(&settings)).unwrap();
        let hosts = named[slug].as_array().unwrap();
        for Host { name, port } in supplier.hosts(&checked) {
            let written = match slug {
                "smtp" => "smtp://{host}:{port}".to_owned(),
                _ if port == 443 => format!("https://{name}"),
                _ => format!("{name}:{port}"),
            };
            assert!(hosts.contains(&written.into()), "{name}:{port} isn't in plugin.json");
        }
    }
    for supplier in suppliers.iter() {
        assert!(
            named.contains_key(supplier.slug()),
            "{} isn't in plugin.json",
            supplier.slug()
        );
    }
}

#[test]
fn it_has_no_way_to_the_app_or_its_database() {
    let manifest = manifest();
    let permissions = &manifest["permissions"];
    assert_eq!(
        (&permissions["database"], &permissions["files"]),
        (&false.into(), &false.into())
    );
    let cargo = include_str!("../../Cargo.toml");
    let (_, dependencies) = cargo.split_once("\n[dependencies]\n").unwrap();
    let (dependencies, _) = dependencies.split_once("\n[dev-dependencies]\n").unwrap();
    for line in dependencies.lines() {
        let name = line.split([' ', '.']).next().unwrap();
        assert!(
            !name.starts_with("componentor") && !name.contains("laravel") && !name.contains("sql"),
            "{name}"
        );
    }
}
