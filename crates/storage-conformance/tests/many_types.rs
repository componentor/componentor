//! The overview is as fast with many content types as with a few: what it asks the storage doesn't grow with them.

#[allow(dead_code, reason = "others use more of it")]
mod memory;

use componentor_core::operations::{Find, NewEntry};
use componentor_storage_conformance::operations::Office;
use memory::{Memory, run};

#[test]
fn many_types_take_no_more_questions_than_one() {
    let storage = Memory::default();
    run(async {
        let office = Office::open(&storage).await;
        let by = office.person("administrator").await;
        let mut names = Vec::new();
        for number in 0..15 {
            let made = office.types().begin(&by, &format!("Kind {number}"), &[]).await.unwrap();
            let name = made.details.name.clone();
            office.types().publish(&by, &name, made.details.version).await.unwrap();
            names.push(name);
        }
        for ty in &names[..3] {
            let new = NewEntry {
                post_type: ty.clone(),
                title: "One".into(),
                ..NewEntry::default()
            };
            office.content().create(&by, &new).await.unwrap();
        }
        let asked = async |count: usize| {
            let types: Vec<_> = names[..count].iter().map(String::as_str).collect();
            let before = storage.asked();
            let found = office.content().newest(&by, &types, &Find::default()).await.unwrap();
            assert_eq!(found.len(), 3);
            storage.asked() - before
        };
        assert_eq!(asked(3).await, asked(15).await);
    });
}
