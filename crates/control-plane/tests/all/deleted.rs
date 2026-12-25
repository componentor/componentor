//! Deleting people again after a restored backup, from a list outside the database (record 0007, Decision 13).

use std::path::{Path, PathBuf};

use crate::support::copies::with_two_copies;
use crate::support::providers::{ANN, BO, Browser, honest};
use crate::support::staff::{CY, id_of, staff};
use crate::support::stand_in::SETTINGS;
use app::{deleted, leaving};
use laravel::db::{self, col, values};
use laravel::foundation::ApplicationBuilder;
use laravel::str::{Uuid, uuid7};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};

fn create() -> Application {
    with_a_folder(app::testing::configure()).create()
}

fn with_a_folder(app: ApplicationBuilder) -> ApplicationBuilder {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("deleted-{}", uuid7()));
    app.with_envs(SETTINGS)
        .with_env("DELETED_ACCOUNTS_DIR", folder.to_str().unwrap())
}

/// The folder of the app that runs, removed at the end of the test.
struct Folder(PathBuf);

impl Folder {
    fn here() -> Self {
        Self(deleted::folder())
    }

    fn file(&self, person: Uuid) -> PathBuf {
        self.0.join(person.to_string())
    }

    /// The IDs on the list.
    fn ids(&self) -> Vec<Uuid> {
        let names = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|file| file.unwrap().file_name());
        names.filter_map(|name| name.to_str().unwrap().parse().ok()).collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn count(table: &str) -> u64 {
    db::table(table).count().await.unwrap()
}

async fn exists(person: Uuid) -> bool {
    let row = db::table("people").filter(col("id").eq(person)).exists();
    row.await.unwrap()
}

async fn trouble() -> String {
    laravel::resolve::<deleted::Trouble>().await.unwrap().now().join("\n")
}

/// The rows of someone, as a backup has them.
struct Backup {
    person: Uuid,
    account: Uuid,
    created_at: Timestamp,
    subject: String,
}

impl Backup {
    async fn of(person: Uuid) -> Self {
        let identity = db::table("identities").filter(col("person_id").eq(person));
        let member = db::table("memberships").filter(col("person_id").eq(person));
        let row = db::table("people").filter(col("id").eq(person));
        Self {
            person,
            account: member.value("account_id").await.unwrap().unwrap(),
            created_at: row.value("created_at").await.unwrap().unwrap(),
            subject: identity.value("provider_user_id").await.unwrap().unwrap(),
        }
    }

    /// The table with the deleted accounts goes back in time too.
    async fn restore(&self) {
        let (person, at) = (self.person, self.created_at);
        db::table("deleted_accounts").delete().await.unwrap();
        db::table("people")
            .insert(values! { id: person, name: "Ann", email: ANN.email, created_at: at, last_signed_in_at: at })
            .await
            .unwrap();
        db::table("accounts")
            .insert(values! { id: self.account, kind: "personal", name: "Ann", created_at: at })
            .await
            .unwrap();
        db::table("memberships")
            .insert(values! { account_id: self.account, person_id: person, role: "owner", created_at: at })
            .await
            .unwrap();
        db::table("identities")
            .insert(values! {
                id: uuid7(), person_id: person, provider: "google", provider_user_id: &self.subject, email: ANN.email,
                email_verified: true, connected_at: at,
            })
            .await
            .unwrap();
    }
}

/// Ann signs up and deletes her account.
async fn ann_leaves(app: &Application) -> Backup {
    Browser::new(app).sign_up("google", ANN).await;
    let backup = Backup::of(id_of(ANN.email).await).await;
    delete(backup.person).await;
    backup
}

async fn delete(person: Uuid) {
    let past = laravel::now().timestamp() - 1.hours();
    db::table("people")
        .filter(col("id").eq(person))
        .update(values! { delete_at: past })
        .await
        .unwrap();
    leaving::delete_due().await.unwrap();
    assert!(!exists(person).await);
}

#[laravel::test(app = create)]
async fn whoever_comes_back_with_a_backup_is_deleted_again(app: Application) {
    let _http = honest();
    let folder = Folder::here();
    let mut bo = Browser::new(&app);
    bo.sign_up("google", BO).await;
    let ann = ann_leaves(&app).await;
    deleted::look().await.unwrap();
    assert_eq!(folder.ids(), [ann.person]);
    // Its ID and the day, and nothing about who it was.
    let text = std::fs::read_to_string(folder.file(ann.person)).unwrap();
    assert!(text.starts_with(&laravel::now().timestamp().strftime("%Y-%m-%d").to_string()));
    assert!(!text.contains("nn"), "{text}");

    ann.restore().await;
    let mut back = Browser::new(&app);
    back.sign_in("google", ANN).await;
    deleted::look().await.unwrap();
    assert!(!exists(ann.person).await);
    assert!(exists(id_of(BO.email).await).await);
    assert_eq!(bo.who().await.as_deref(), Some(BO.email));
    assert_eq!(back.who().await, None);
    // The day is still the first one, and the table has it again.
    assert_eq!(std::fs::read_to_string(folder.file(ann.person)).unwrap(), text);
    assert_eq!((count("accounts").await, count("deleted_accounts").await), (1, 1));
    let again = db::table("audit_log").filter(col("action").eq("deleted_again")).count();
    assert_eq!(again.await.unwrap(), 1);
    assert_eq!(trouble().await, "");

    // She can make a new account, which has another ID and stays.
    back.sign_up("google", ANN).await;
    app.travel(1.hours());
    deleted::look().await.unwrap();
    assert_eq!(back.who().await.as_deref(), Some(ANN.email));
}

#[laravel::test(app = create)]
async fn a_missing_list_deletes_nobody_and_is_written_again(app: Application) {
    let _http = honest();
    let folder = Folder::here();
    let ann = ann_leaves(&app).await;
    // As after a crash between the deletion and the file, and after the folder is lost.
    for _ in 0..2 {
        deleted::look().await.unwrap();
        assert_eq!(folder.ids(), [ann.person]);
        std::fs::remove_dir_all(&folder.0).unwrap();
    }
    // Both are gone: nothing can be known.
    ann.restore().await;
    deleted::look().await.unwrap();
    assert!(exists(ann.person).await);
    assert_eq!(folder.ids().len(), 0);
    assert_eq!(trouble().await, "");
}

#[laravel::test(app = create)]
async fn a_wrong_file_deletes_nobody(app: Application) {
    let _http = honest();
    let folder = Folder::here();
    Browser::new(&app).sign_up("google", BO).await;
    let bo = id_of(BO.email).await;
    let ann = ann_leaves(&app).await;
    deleted::look().await.unwrap();
    let real = std::fs::read_to_string(folder.file(ann.person)).unwrap();
    let (day, signature) = real.trim().split_once('\n').unwrap();

    let wrong = [
        String::new(),
        real.clone(),
        day.to_owned(),
        format!("{day}\n{}\n", signature.to_uppercase()),
        format!("2020-01-01\n{signature}\n"),
        "x".repeat(100_000),
    ];
    for text in wrong {
        std::fs::write(folder.file(bo), &text).unwrap();
        deleted::look().await.unwrap();
        assert!(exists(bo).await, "{text:.80}");
        let trouble = trouble().await;
        assert!(trouble.contains("were changed: 1."), "{trouble}");
    }
    // Staff see it too.
    let mut cy = staff(&app, CY).await;
    cy.get("/staff").await.assert_see("Something is wrong on the server");
    std::fs::remove_file(folder.file(bo)).unwrap();
    deleted::look().await.unwrap();
    cy.get("/staff").await.assert_dont_see("Something is wrong");

    // One of ours that was changed is put right.
    std::fs::write(folder.file(ann.person), "x").unwrap();
    std::fs::write(folder.0.join("lost+found"), "x").unwrap();
    deleted::look().await.unwrap();
    assert_eq!(std::fs::read_to_string(folder.file(ann.person)).unwrap(), real);
    assert_eq!(trouble().await, "");
}

#[laravel::test(app = create)]
async fn a_folder_that_cannot_be_used_is_said_loudly_and_deletes_nobody(app: Application) {
    let _http = honest();
    let folder = Folder::here();
    // There's a file where the folder should be.
    std::fs::write(&folder.0, "x").unwrap();
    let ann = ann_leaves(&app).await;
    ann.restore().await;
    deleted::look().await.unwrap();
    assert!(exists(ann.person).await);
    let said = trouble().await;
    assert!(said.contains("couldn’t be read or written"), "{said}");
    std::fs::remove_file(&folder.0).unwrap();
    deleted::look().await.unwrap();
    assert_eq!(trouble().await, "");
}

#[laravel::test(app = create)]
async fn the_only_owner_of_an_organization_stays_and_we_hear_about_it(app: Application) {
    let _http = honest();
    let _folder = Folder::here();
    let ann = ann_leaves(&app).await;
    deleted::look().await.unwrap();
    ann.restore().await;
    let (organization, at) = (uuid7(), ann.created_at);
    db::table("accounts")
        .insert(values! { id: organization, kind: "organization", name: "We", created_at: at })
        .await
        .unwrap();
    for (person, role) in [(ann.person, "owner"), (uuid7(), "member")] {
        db::table("memberships")
            .insert(values! { account_id: organization, person_id: person, role: role, created_at: at })
            .await
            .unwrap();
    }
    deleted::look().await.unwrap();
    assert!(exists(ann.person).await);
    assert!(trouble().await.contains("can’t delete again: 1."));

    // With nobody else in it, the backup brought it back too, and it goes with her.
    db::table("memberships")
        .filter(col("role").eq("member"))
        .delete()
        .await
        .unwrap();
    deleted::look().await.unwrap();
    assert!(!exists(ann.person).await);
    assert_eq!((count("accounts").await, trouble().await), (0, String::new()));
}

#[laravel::test(app = create)]
async fn an_account_leaves_the_list_after_13_months(app: Application) {
    let _http = honest();
    let folder = Folder::here();
    ann_leaves(&app).await;
    deleted::look().await.unwrap();
    app.travel((395 * 24).hours());
    deleted::look().await.unwrap();
    assert_eq!((folder.ids().len(), count("deleted_accounts").await), (1, 1));
    app.travel((2 * 24).hours());
    deleted::look().await.unwrap();
    assert_eq!((folder.ids().len(), count("deleted_accounts").await), (0, 0));
}

/// Two copies, each with a folder of its own, as on two computers.
#[tokio::test(flavor = "multi_thread")]
async fn copies_without_a_shared_folder_know_the_same() -> laravel::Result<()> {
    with_two_copies(with_a_folder, async |one, two| {
        let _http = one.scope(async || honest()).await;
        let here = one.scope(async || Folder::here()).await;
        let there = two.scope(async || Folder::here()).await;
        let ann = one.scope(async || ann_leaves(one).await).await;
        let look = async || deleted::look().await.unwrap();
        for _ in 0..8 {
            tokio::join!(one.scope(look), two.scope(look));
            assert_eq!((here.ids(), there.ids()), (vec![ann.person], vec![ann.person]));
            one.scope(async || ann.restore().await).await;
            tokio::join!(one.scope(look), two.scope(look));
            assert!(!one.scope(async || exists(ann.person).await).await);
        }
        // Only the second still has its folder.
        std::fs::remove_dir_all(&here.0).unwrap();
        one.scope(async || ann.restore().await).await;
        one.scope(look).await;
        assert!(one.scope(async || exists(ann.person).await).await);
        two.scope(look).await;
        assert!(!one.scope(async || exists(ann.person).await).await);
        one.scope(look).await;
        assert_eq!(here.ids(), [ann.person]);
    })
    .await
}
