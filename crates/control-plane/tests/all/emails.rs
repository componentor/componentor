//! Emails about an account: which ones, to whom, what they say, and what happens when they can't be sent (record 0007,
//! Decisions 3 to 9).

use std::time::Duration;

use crate::support::authenticator::{Device, RECOVERY};
use crate::support::hosting::HOSTING;
use crate::support::mailbox::{self, Mail, Mailbox, News, SIGNATURE, create, try_again};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::staff::{CY, id_of, staff};
use crate::support::stand_in::SETTINGS;
use app::audit::{self, Action, By};
use app::emails::{clean_up, send_due};
use app::{leaving, people};
use componentor_email::{NetworkError, Outcome, Problem};
use laravel::db::{self, col, values};
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};

const REPORTS: &str = "/email/reports";
const DELETE: &str = "/account/delete";

/// Ann's login at GitHub, with another address.
const WORK: Someone = Someone {
    id: 11,
    name: "Ann",
    email: "ann@work.example",
    verified: true,
};

/// The login of whoever got into Ann's account.
const THIEF: Someone = Someone {
    id: 66,
    name: "Mallory",
    email: "mallory@example.com",
    verified: true,
};

async fn count(table: &str) -> u64 {
    db::table(table).count().await.unwrap()
}

/// How many emails still have their text.
async fn waiting() -> u64 {
    let rows = db::table("emails").filter(col("content").is_not_null());
    rows.count().await.unwrap()
}

fn who_got(mails: &[Mail]) -> Vec<&str> {
    mails.iter().map(|mail| mail.to.as_str()).collect()
}

/// The subject that every one of these has.
#[track_caller]
fn subject(mails: &[Mail]) -> &str {
    let first = mails.first().expect("an email came").subject.as_str();
    assert!(mails.iter().all(|mail| mail.subject == first), "{mails:?}");
    first
}

/// Nothing in an email helps whoever reads it on the way, or calls anyone by name.
#[track_caller]
fn assert_says_no_more_than_needed(mails: &[Mail]) {
    for mail in mails {
        for part in [&mail.text, &mail.html] {
            for never in [
                "127.0.0.1",
                "10.0.0.",
                "Ann",
                "Mallory",
                "@example.com",
                "@work.example",
                "<img",
                "?token",
            ] {
                assert!(!part.contains(never), "{never} is in it:\n{part}");
            }
            assert!(part.contains("No email from us signs you in"));
        }
        assert!(mail.html.contains("prefers-color-scheme: dark"));
        assert!(!mail.html.contains("src="));
        // Every link leads to an ordinary page of ours.
        for address in mail.html.split("href=\"").skip(1) {
            let address = address.split('"').next().unwrap();
            let is_ours = address.starts_with(&laravel::config().app.url) && !address.contains('?');
            assert!(is_ours || address == "mailto:post@siglar.no", "{address}");
        }
    }
}

/// Ann with two addresses, whose first emails came long ago.
async fn ann(app: &Application) -> Browser<'_> {
    let mut ann = Browser::new(app);
    ann.sign_up("google", ANN).await;
    ann.connect("github", WORK)
        .await
        .assert_redirect_to("/account/security");
    app.travel(8.days());
    Mailbox::here().await.open().await;
    ann.sign_in("google", ANN).await;
    ann
}

// What is told, and to whom.

#[laravel::test(app = create)]
async fn the_first_change_is_told_at_once_and_the_next_ones_together(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    assert_eq!(mailbox.open().await.len(), 0, "a new account is no news");

    app.freeze_second();
    ann.connect("github", WORK).await;
    let mails = mailbox.open().await;
    assert_eq!(who_got(&mails), [ANN.email, WORK.email]);
    assert_eq!(subject(&mails), "Your account: GitHub was connected");
    assert_says_no_more_than_needed(&mails);

    let mut device = Device::new();
    app.travel(1.minutes());
    ann.add_passkey(&mut device, "<script>alert(1)</script>").await;
    app.travel(1.minutes());
    ann.save_codes(RECOVERY).await;
    app.travel(1.minutes());
    ann.save_codes(RECOVERY).await;
    app.travel(1.minutes());
    ann.save_codes(RECOVERY).await;
    assert_eq!(mailbox.open().await.len(), 0);
    app.travel(5.minutes());
    assert_eq!(mailbox.open().await.len(), 0);
    app.travel(1.minutes());
    let mails = mailbox.open().await;
    assert_eq!(who_got(&mails), [ANN.email, WORK.email]);
    assert_eq!(subject(&mails), "Your account: 3 changes");
    assert_says_no_more_than_needed(&mails);
    let text = &mails[0].text;
    for says in [
        "A passkey was added, ",
        "Recovery codes were saved, ",
        "The recovery codes were replaced, 2 times, last on ",
        "a login that was connected before can still undo that",
    ] {
        assert!(text.contains(says), "{says}:\n{text}");
    }
    assert!(
        !mails[0].html.contains("script"),
        "the name of a passkey is nobody's business"
    );

    // Much later, a change is a first one again.
    app.travel(1.hours());
    ann.use_passkey(&device, "confirm").await;
    ann.save_codes(RECOVERY).await;
    assert_eq!(mailbox.open().await.len(), 2);
}

/// The table in Decision 9, and nothing else.
#[laravel::test(app = create)]
async fn only_what_the_record_lists_is_told(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let by = By {
        person: id_of(ANN.email).await,
        ip: [127, 0, 0, 1].into(),
    };
    let told = [
        Action::LoginConnected,
        Action::LoginRemoved,
        Action::PasskeyAdded,
        Action::PasskeyRemoved,
        Action::AppAdded,
        Action::AppRemoved,
        Action::RecoveryCodesAdded,
        Action::RecoveryCodesReplaced,
        Action::TwoFactorOn,
        Action::TwoFactorOff,
        Action::ProtectionUndone,
        Action::DeletionAsked,
        Action::AccountKept,
        Action::DeletionDropped,
    ];
    for action in told {
        audit::record(by, action, None, Some("google")).await.unwrap();
        let mails = mailbox.open().await;
        assert_eq!(who_got(&mails), [ANN.email], "{action:?}");
        assert!(
            !mails[0].text.contains('_'),
            "{action:?} has no words:\n{}",
            mails[0].text
        );
        assert_says_no_more_than_needed(&mails);
        app.travel(10.minutes());
    }
    let not_told = [
        Action::AccountCreated,
        Action::SignedIn,
        Action::Confirmed,
        Action::SignedOutEverywhere,
        Action::SecondStepPassed,
        Action::SecondStepFailed,
        Action::ConfirmFailed,
        Action::PasskeyRefused,
        Action::RecoveryCodeUsed,
        Action::NameChanged,
        Action::ContactChanged,
        Action::DataDownloaded,
        Action::SiteNameReserved,
        Action::SiteNameReleased,
        Action::PersonBlocked,
        Action::BlockLifted,
        Action::NamesWarned,
        Action::NamesDecided,
        Action::StaffAdded,
        Action::DeletedAgain,
    ];
    for action in not_told {
        audit::record(by, action, None, None).await.unwrap();
    }
    assert_eq!((mailbox.open().await.len(), waiting().await), (0, 0));
}

#[laravel::test(app = create)]
async fn another_contact_address_is_told_to_the_old_and_the_new_one(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut ann = ann(&app).await;
    ann.connect(
        "google",
        Someone {
            id: 12,
            email: "ann@third.example",
            ..ANN
        },
    )
    .await;
    mailbox.open().await;
    app.travel(1.hours());
    ann.sign_in("google", ANN).await;
    ann.post("/account/details/email", &[("email", WORK.email)])
        .await
        .assert_redirect_to("/account/details");
    let mails = mailbox.open().await;
    assert_eq!(who_got(&mails), [ANN.email, WORK.email]);
    assert_eq!(
        subject(&mails),
        "Your account: The address where we reach you was changed"
    );
    assert_says_no_more_than_needed(&mails);
}

fn with_hosting() -> Application {
    let app = app::testing::prepare(mailbox::configure(&Mailbox::default()));
    app.with_envs(SETTINGS)
        .with_env("EMAIL_SUPPLIER", "mailbox")
        .with_envs(HOSTING)
        .create()
}

/// The sites are gone when the last email is written, so it must have been noted which they were.
#[laravel::test(app = with_hosting)]
async fn both_emails_about_a_deletion_name_the_sites(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut ann = ann(&app).await;
    ann.makes("bakery").await;
    ann.post(DELETE, &[]).await.assert_redirect_to("/account");
    let asked = mailbox.open().await;
    app.travel((7 * 24 + 1).hours());
    leaving::delete_due().await.unwrap();
    let done = mailbox.open().await;
    for (mails, says) in [(asked, "are deleted with it:"), (done, "were deleted with it:")] {
        assert_eq!(who_got(&mails), [ANN.email, WORK.email]);
        let text = &mails[0].text;
        assert!(text.contains(says) && text.contains("bakery.componentor.app"), "{text}");
    }
}

#[laravel::test(app = with_hosting)]
async fn the_warning_about_an_unused_account_names_the_sites_that_were_stopped(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut ann = ann(&app).await;
    let page = ann.makes("bakery").await;
    ann.post(&format!("{page}/site/stop"), &[]).await;
    for (days, count) in [(720, 0), (20, 1)] {
        app.travel((days * 24).hours());
        app::unused::look().await.unwrap();
        let mails = mailbox.open().await;
        assert_eq!(mails.len(), count, "{mails:?}");
        if let Some(mail) = mails.first() {
            assert!(mail.subject.starts_with("Your unused account will be deleted on "));
            assert!(mail.text.contains("bakery.componentor.app"), "{}", mail.text);
        }
    }
}

#[laravel::test(app = create)]
async fn a_deletion_is_told_from_the_first_day_to_the_last(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut ann = ann(&app).await;
    ann.post(DELETE, &[]).await.assert_redirect_to("/account");
    let mails = mailbox.open().await;
    assert_eq!(who_got(&mails), [ANN.email, WORK.email]);
    let on = (laravel::now().timestamp() + (7 * 24).hours())
        .strftime("%B %-d, %Y")
        .to_string();
    assert_eq!(subject(&mails), format!("Your account will be deleted on {on}"));
    assert!(mails[0].text.contains("Press “Keep my account”"));

    app.travel(1.hours());
    ann.post("/account/keep", &[]).await;
    let mails = mailbox.open().await;
    assert_eq!(who_got(&mails), [ANN.email, WORK.email]);
    assert_eq!(
        subject(&mails),
        "Your account: The account was kept, so it won’t be deleted"
    );

    // Asked and kept within minutes: the email doesn't say that it will be deleted.
    app.travel(1.minutes());
    ann.sign_in("google", ANN).await;
    ann.post(DELETE, &[]).await;
    ann.post("/account/keep", &[]).await;
    app.travel(10.minutes());
    assert_eq!(subject(&mailbox.open().await), "Your account: 2 changes");

    app.travel(1.hours());
    ann.sign_in("google", ANN).await;
    ann.post(DELETE, &[]).await;
    assert_eq!(mailbox.open().await.len(), 2);
    app.travel((7 * 24).hours());
    leaving::delete_due().await.unwrap();
    assert_eq!(count("people").await, 0);
    let mails = mailbox.open().await;
    assert_eq!(who_got(&mails), [ANN.email, WORK.email]);
    assert_eq!(subject(&mails), "Your Componentor account is deleted");
    assert_says_no_more_than_needed(&mails);
}

/// The email about the deletion goes out after everything else about the person is gone, and then the addresses go too,
/// here and at the supplier.
#[laravel::test(app = create)]
async fn after_a_deletion_the_addresses_are_forgotten_everywhere(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut ann = ann(&app).await;
    let mut device = Device::new();
    ann.add_passkey(&mut device, "Key").await;
    app.travel((8 * 24).hours());
    mailbox.open().await;
    ann.use_passkey(&device, "sign-in").await;
    ann.save_codes(RECOVERY).await;
    mailbox.open().await;
    ann.save_codes(RECOVERY).await;
    ann.post(DELETE, &[("at_once", "true")]).await.assert_ok();
    assert_eq!(count("people").await, 0);
    let mails = mailbox.open().await;
    assert_eq!(who_got(&mails), [ANN.email, WORK.email]);
    // What had to wait goes along.
    assert!(
        mails[0]
            .text
            .contains("Shortly before that:\n\n- The recovery codes were replaced")
    );

    assert_eq!(waiting().await, 0);
    assert_eq!(mailbox.forgotten().len(), 0);
    // Somebody uses one of them again by then.
    app.travel((2 * 24).hours());
    let mut again = Browser::new(&app);
    again.sign_up("google", ANN).await;
    app.travel((24 + 1).hours());
    mailbox.open().await;
    assert_eq!(mailbox.forgotten(), [WORK.email]);
    let gone = db::table("emails")
        .filter(col("kind").is_in(["deleted", "forget"]))
        .count();
    assert_eq!(gone.await.unwrap(), 0);
}

#[laravel::test(app = create)]
async fn an_empty_account_that_goes_is_told_to_its_own_address(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    Browser::new(&app).sign_up("github", BO).await;
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.connect("github", BO).await.assert_redirect_to("/sign-in/new-login");
    ann.post("/account/logins", &[("delete_empty", "true")])
        .await
        .assert_redirect_to("/account/security");
    let mails = mailbox.open().await;
    let all: Vec<_> = mails
        .iter()
        .map(|mail| (mail.to.as_str(), mail.subject.as_str()))
        .collect();
    assert_eq!(
        all,
        [
            (ANN.email, "Your account: GitHub was connected"),
            (BO.email, "Your Componentor account is deleted"),
            (BO.email, "Your account: GitHub was connected"),
        ]
    );
    assert!(mails[1].text.contains("its login opens another account now"));
}

/// Only addresses that a provider has verified.
#[laravel::test(app = create)]
async fn nobody_gets_an_email_at_an_address_that_someone_only_claims(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let claimed = Someone { verified: false, ..BO };
    ann.connect("google", claimed)
        .await
        .assert_redirect_to("/account/security");
    ann.connect("github", claimed).await;
    assert_eq!(who_got(&mailbox.open().await), [ANN.email]);
    assert_eq!(
        db::table("emails")
            .filter(col("address").eq(BO.email))
            .count()
            .await
            .unwrap(),
        0
    );
}

// A thief who got into a login.

/// Whatever a thief does first, the owner hears about all of it, also after their address is taken off the account.
#[laravel::test(app = create)]
async fn a_thief_cannot_stop_the_emails_to_the_owner(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;

    let mut thief = Browser::new(&app);
    thief.sign_in("google", ANN).await;
    thief
        .connect("github", THIEF)
        .await
        .assert_redirect_to("/account/security");
    assert_eq!(who_got(&mailbox.open().await), [ANN.email, THIEF.email]);
    app.travel(1.minutes());
    thief.post("/account/details/email", &[("email", THIEF.email)]).await;
    // Nothing about the thief's address: it's not in any email.
    app.travel(1.hours());
    let mails = mailbox.open().await;
    assert_eq!(who_got(&mails), [ANN.email, THIEF.email]);
    assert_says_no_more_than_needed(&mails);

    // The owner doesn't look for a week. Then the owner's login goes.
    app.travel((7 * 24).hours());
    thief.sign_in("github", THIEF).await;
    let login: Option<Uuid> = db::table("identities")
        .filter(col("provider").eq("google"))
        .value("id")
        .await
        .unwrap();
    thief
        .post(&format!("/account/logins/{}/remove", login.unwrap()), &[])
        .await
        .assert_redirect_to("/account/security");
    assert_eq!(count("identities").await, 1);
    let mails = mailbox.open().await;
    assert_eq!(who_got(&mails), [ANN.email, THIEF.email]);
    assert_eq!(subject(&mails), "Your account: Google was disconnected");
    assert!(mails[0].text.contains("This address no longer belongs to the account."));
    assert!(!mails[1].text.contains("no longer belongs"));

    // And everything after that, until the account is gone.
    app.travel(1.hours());
    thief.sign_in("github", THIEF).await;
    thief.add_passkey(&mut Device::new(), "Mine").await;
    assert_eq!(who_got(&mailbox.open().await), [ANN.email, THIEF.email]);
    app.travel((24 * 13).hours());
    clean_up().await.unwrap();
    people::find(id_of(THIEF.email).await).await.unwrap().unwrap();
    db::table("people")
        .update(values! { delete_at: laravel::now().timestamp() - 1.seconds() })
        .await
        .unwrap();
    leaving::delete_due().await.unwrap();
    let mails = mailbox.open().await;
    assert_eq!(who_got(&mails), [ANN.email, THIEF.email]);
    assert_eq!(subject(&mails), "Your Componentor account is deleted");
}

/// The other way round: the owner throws the thief out. The thief still hears for 30 days, and nothing after.
#[laravel::test(app = create)]
async fn an_address_that_left_hears_for_30_days(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut ann = ann(&app).await;
    let login: Option<Uuid> = db::table("identities")
        .filter(col("provider").eq("github"))
        .value("id")
        .await
        .unwrap();
    ann.post(&format!("/account/logins/{}/remove", login.unwrap()), &[])
        .await;
    assert_eq!(who_got(&mailbox.open().await), [ANN.email, WORK.email]);
    let later = async |browser: &mut Browser<'_>, hours: i64| {
        app.travel(hours.hours());
        browser.sign_in("google", ANN).await;
        clean_up().await.unwrap();
        browser.post(DELETE, &[]).await;
        browser.post("/account/keep", &[]).await;
        let first = mailbox.open().await;
        app.travel(1.hours());
        mailbox.open().await;
        first
    };
    assert_eq!(who_got(&later(&mut ann, 29 * 24).await), [ANN.email, WORK.email]);
    assert_eq!(who_got(&later(&mut ann, 24).await), [ANN.email]);
    assert_eq!(count("former_addresses").await, 0);
}

/// A thief changes the address at the provider, and signs in once more.
#[laravel::test(app = create)]
async fn an_address_that_changed_at_the_provider_still_hears(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut ann = ann(&app).await;
    let moved = Someone {
        email: "moved@example.net",
        ..WORK
    };
    ann.sign_in("github", moved).await;
    ann.sign_in("github", moved).await;
    ann.post(DELETE, &[]).await;
    let mails = mailbox.open().await;
    assert_eq!(who_got(&mails), [ANN.email, WORK.email, "moved@example.net"]);
    // It comes back: then it's an ordinary address again.
    ann.sign_in("github", WORK).await;
    app.travel(1.hours());
    ann.post("/account/keep", &[]).await;
    let mails = mailbox.open().await;
    assert_eq!(who_got(&mails), [ANN.email, WORK.email, "moved@example.net"]);
    assert!(!mails[1].text.contains("no longer belongs"));
    assert!(mails[2].text.contains("no longer belongs"));
}

// Saving and sending.

#[laravel::test(app = create)]
async fn what_happened_and_its_email_are_saved_together(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let person = id_of(ANN.email).await;
    let undone: laravel::Result<()> = db::transaction(async |_| {
        audit::record_by_app(person, Action::PasskeyAdded).await?;
        Err(std::io::Error::other("something else failed").into())
    })
    .await;
    assert!(undone.is_err());
    assert_eq!((waiting().await, mailbox.open().await.len()), (0, 0));

    // The app stops right after the change is saved. The next copy sends it.
    audit::record_by_app(person, Action::PasskeyAdded).await.unwrap();
    app.travel((2 * 24).hours());
    assert_eq!(mailbox.open().await.len(), 1);
    assert_eq!(mailbox.open().await.len(), 0);
    // Its text is gone, and after a week the rest too.
    assert_eq!((waiting().await, count("emails").await), (0, 1));
    app.travel((7 * 24).hours());
    clean_up().await.unwrap();
    assert_eq!(count("emails").await, 0);
}

/// The app stops while the supplier has the email, before anyone could write that down.
#[laravel::test(app = create)]
async fn a_copy_that_stops_midway_is_followed_by_another_one(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    app.freeze_second();
    audit::record_by_app(id_of(ANN.email).await, Action::PasskeyAdded)
        .await
        .unwrap();
    let claimed = laravel::now().timestamp() + 5.minutes();
    db::table("emails")
        .update(values! { claim: Uuid::from_u128(1), claimed_until: claimed, tries: 1 })
        .await
        .unwrap();
    // What happens now can't be in that email any more.
    audit::record_by_app(id_of(ANN.email).await, Action::PasskeyRemoved)
        .await
        .unwrap();
    assert_eq!(mailbox.open().await.len(), 0);
    app.travel(5.minutes());
    assert_eq!(subject(&mailbox.open().await), "Your account: A passkey was added");
    app.travel(10.minutes());
    assert_eq!(subject(&mailbox.open().await), "Your account: A passkey was removed");
}

/// The waits get longer, and after 3 days it's over.
#[laravel::test(app = create)]
async fn a_supplier_that_is_down_is_tried_for_three_days(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    app.freeze_second();
    mailbox.always(Some(try_again(None)));
    audit::record_by_app(id_of(ANN.email).await, Action::PasskeyAdded)
        .await
        .unwrap();
    let began = laravel::now().timestamp();
    let mut minutes = Vec::new();
    loop {
        let minute = laravel::now().timestamp().duration_since(began).as_mins();
        if minute >= 3 * 24 * 60 + 10 {
            break;
        }
        send_due().await.unwrap();
        if mailbox.tries() > 0 {
            minutes.push(minute);
        }
        // Every minute while it matters which one it is.
        app.travel(if minute < 840 { 1.minutes() } else { 10.minutes() });
    }
    let first: Vec<_> = minutes.iter().take(9).copied().collect();
    assert_eq!(first, [0, 1, 6, 21, 51, 111, 231, 471, 831]);
    assert!(minutes.last().unwrap() > &(3 * 24 * 60 - 6 * 60 - 1), "{minutes:?}");
    assert_eq!(count("emails").await, 0, "its text isn't kept");

    // One that gets through on the way comes once.
    audit::record_by_app(id_of(ANN.email).await, Action::PasskeyRemoved)
        .await
        .unwrap();
    send_due().await.unwrap();
    mailbox.always(None);
    app.travel(1.minutes());
    assert_eq!(mailbox.open().await.len(), 1);
    app.travel(1.hours());
    assert_eq!(mailbox.open().await.len(), 0);
}

#[laravel::test(app = create)]
async fn when_the_supplier_asks_us_to_wait_nothing_goes_out(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    ann(&app).await;
    app.freeze_second();
    mailbox.tries();
    mailbox.answer(try_again(Some(Duration::from_mins(30))));
    audit::record_by_app(id_of(ANN.email).await, Action::PasskeyAdded)
        .await
        .unwrap();
    assert_eq!(mailbox.open().await.len(), 0);
    app.travel(29.minutes());
    assert_eq!((mailbox.open().await.len(), mailbox.tries()), (0, 1));
    app.travel(1.minutes());
    assert_eq!(mailbox.open().await.len(), 2);
}

/// A wrong key isn't the email's fault. Someone puts it right, and it goes out.
#[laravel::test(app = create)]
async fn a_wrong_key_loses_no_email(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    ann(&app).await;
    mailbox.tries();
    mailbox.answer(Outcome::TryAgain {
        after: None,
        maybe_sent: false,
        reason: Problem::Key.into(),
    });
    audit::record_by_app(id_of(ANN.email).await, Action::PasskeyAdded)
        .await
        .unwrap();
    assert_eq!(
        (mailbox.open().await.len(), mailbox.tries()),
        (0, 1),
        "the second isn't tried in vain"
    );
    app.travel(1.minutes());
    assert_eq!(mailbox.open().await.len(), 2);
}

/// Some fail and others don't: nobody waits for long because of someone else's address.
#[laravel::test(app = create)]
async fn one_that_fails_holds_the_others_up_only_for_a_moment(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    ann(&app).await;
    mailbox.answer(Outcome::TryAgain {
        after: None,
        maybe_sent: true,
        reason: Problem::Network(NetworkError::TimedOut).into(),
    });
    audit::record_by_app(id_of(ANN.email).await, Action::PasskeyAdded)
        .await
        .unwrap();
    assert_eq!(mailbox.open().await.len(), 1);
    app.travel(1.minutes());
    assert_eq!(mailbox.open().await.len(), 1);
}

#[laravel::test(app = create)]
async fn an_email_that_is_refused_is_not_tried_again(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut ann = ann(&app).await;
    let person = id_of(ANN.email).await;
    mailbox.tries();
    // The email is the problem, not the address.
    mailbox.answer(Outcome::Refused {
        reason: Problem::Rejected.into(),
    });
    audit::record_by_app(person, Action::PasskeyAdded).await.unwrap();
    assert_eq!(mailbox.open().await.len(), 1);
    ann.get("/account").await.assert_dont_see("emails don’t reach you");
    app.travel(1.hours());
    assert_eq!(mailbox.open().await.len(), 0);

    mailbox.answer(Outcome::Refused {
        reason: Problem::Address.into(),
    });
    audit::record_by_app(person, Action::PasskeyAdded).await.unwrap();
    assert_eq!(mailbox.open().await.len(), 1);
    assert_eq!(count("unreachable_addresses").await, 1);
    app.travel(1.hours());
    audit::record_by_app(person, Action::PasskeyAdded).await.unwrap();
    assert_eq!(mailbox.open().await.len(), 1, "the other address still hears");
}

// What the supplier tells us later.

async fn tell(app: &Application, news: &[(&str, &str, &str)]) -> TestResponse {
    let news: Vec<_> = news
        .iter()
        .map(|(event, id, why)| News {
            event: (*event).to_owned(),
            id: (*id).to_owned(),
            address: ANN.email.to_owned(),
            why: (*why).to_owned(),
        })
        .collect();
    app.post(REPORTS)
        .header(SIGNATURE.0, SIGNATURE.1)
        .json(serde_json::to_value(news).unwrap())
        .await
}

#[laravel::test(app = create)]
async fn an_address_that_fails_asks_for_another_one(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut ann = ann(&app).await;
    let person = id_of(ANN.email).await;
    audit::record_by_app(person, Action::PasskeyAdded).await.unwrap();
    let mails = mailbox.open().await;
    let id = mails[0].id.clone();
    assert_eq!(mails[0].to, ANN.email);

    // Without the signature, nothing is believed.
    let forged = json!([{ "event": "1", "id": id, "address": ANN.email, "why": "address" }]);
    app.post(REPORTS).json(&forged).await.assert_status(403);
    // Not about the address, about nobody, or not ours.
    let harmless = [
        ("2", id.as_str(), "blocked"),
        ("3", &id, "other"),
        ("4", "x", "address"),
    ];
    tell(&app, &harmless).await.assert_status(204);
    let unknown = Uuid::from_u128(4).to_string();
    tell(&app, &[("5", &unknown, "address")]).await.assert_status(204);
    assert_eq!(count("unreachable_addresses").await, 0);
    app.post(REPORTS)
        .header(SIGNATURE.0, SIGNATURE.1)
        .json(json!({ "a": 1 }))
        .await
        .assert_status(400);

    let answer = tell(&app, &[("6", &id, "address")]).await;
    answer.assert_status(204);
    assert_eq!(answer.header("set-cookie"), None);
    let page = ann.get("/account").await;
    page.assert_see("Our emails don’t reach you at ann@example.com.");

    // It works again, and the supplier has to know. The same news again changes nothing.
    ann.post("/account/reachable", &[]).await.assert_redirect_to("/account");
    ann.get("/account").await.assert_dont_see("emails don’t reach you");
    mailbox.open().await;
    assert_eq!(mailbox.forgotten(), [ANN.email]);
    tell(&app, &[("6", &id, "address")]).await.assert_status(204);
    assert_eq!(count("unreachable_addresses").await, 0);
    // But a new complaint does.
    tell(&app, &[("7", &id, "complaint")]).await.assert_status(204);
    ann.get("/account").await.assert_see("Our emails don’t reach you");
    // Or another address takes over.
    ann.post("/account/details/email", &[("email", WORK.email)]).await;
    ann.get("/account").await.assert_dont_see("emails don’t reach you");
    assert_eq!(
        who_got(&mailbox.open().await).len(),
        0,
        "they come together in 10 minutes"
    );
    app.travel(10.minutes());
    assert_eq!(who_got(&mailbox.open().await), [WORK.email]);

    app.travel(26.hours());
    clean_up().await.unwrap();
    assert_eq!(count("email_reports").await, 0);
}

#[laravel::test(app = create)]
async fn a_report_about_someone_who_is_gone_changes_nothing(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    ann(&app).await;
    let person = id_of(ANN.email).await;
    db::table("people")
        .update(values! { delete_at: laravel::now().timestamp() - 1.seconds() })
        .await
        .unwrap();
    leaving::delete_due().await.unwrap();
    let mails = mailbox.open().await;
    tell(&app, &[("1", &mails[0].id, "address")]).await.assert_status(204);
    assert_eq!(count("unreachable_addresses").await, 0);
    assert!(people::find(person).await.unwrap().is_none());
}

#[laravel::test(app = create)]
async fn a_report_can_be_only_so_long(app: Application) {
    let long = vec![b'x'; 1024 * 1024 + 1];
    let answer = app
        .post(REPORTS)
        .header(SIGNATURE.0, SIGNATURE.1)
        .header("content-type", "application/json")
        .body(long)
        .await;
    answer.assert_status(413);
}

#[laravel::test(app = create)]
async fn someone_who_is_blocked_is_not_asked_for_an_address(app: Application) {
    let _http = honest();
    let mut ann = ann(&app).await;
    let person = id_of(ANN.email).await;
    db::table("unreachable_addresses")
        .insert(values! { person_id: person, address: ANN.email, since: laravel::now().timestamp() })
        .await
        .unwrap();
    ann.get("/account").await.assert_see("emails don’t reach you");
    staff(&app, CY).await.block(person).await;
    let answer = ann.go("google", "sign-in", ANN).await;
    ann.follow(&answer)
        .await
        .assert_ok()
        .assert_dont_see("emails don’t reach you");
}

// Notices.

#[laravel::test(app = create)]
async fn a_notice_goes_to_every_contact_address_after_everything_else(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut ann = ann(&app).await;
    Browser::new(&app).sign_up("google", BO).await;
    let day = (laravel::now().timestamp() + (40 * 24).hours())
        .strftime("%Y-%m-%d")
        .to_string();
    let title = "New <terms>";
    app.command_args([
        "notice:add",
        "--by",
        "Test",
        "--title",
        title,
        "--text",
        "We <b>added</b> a part.\nRead it.",
        "--link",
        "/terms",
        "--applies",
        &day,
        "--changes",
        "https://example.com/changes",
    ])
    .expects_confirmation("Show it to everyone?", true)
    .await
    .assert_successful()
    .assert_output_contains("2 people will see it")
    .assert_error_output_contains("2 emails are on their way");
    ann.post(DELETE, &[]).await;

    // The warnings overtake it.
    mailbox.answer(Outcome::Accepted { id: None });
    mailbox.answer(Outcome::Accepted { id: None });
    mailbox.answer(try_again(Some(Duration::from_mins(1))));
    let mails = mailbox.open().await;
    assert!(subject(&mails).starts_with("Your account will be deleted"));
    app.travel(1.minutes());
    let mails = mailbox.open().await;
    assert_eq!(who_got(&mails), [ANN.email, BO.email]);
    assert_eq!(subject(&mails), title);
    let html = &mails[0].html;
    assert!(
        html.contains("We &lt;b&gt;added&lt;&#x2f;b&gt;") || html.contains("We &lt;b&gt;added&lt;/b&gt;"),
        "{html}"
    );
    assert!(html.contains("New &lt;terms&gt;") && !html.contains("<b>added"));
    assert!(html.contains("https://example.com/changes"));
    assert!(
        mails[0]
            .text
            .contains("We <b>added</b> a part.\nRead it.\n\nThe new terms apply from ")
    );
    assert!(mails[0].text.contains("/account/delete"));
}

#[laravel::test(app = create)]
async fn a_notice_with_a_key_needs_no_yes_and_goes_out_once(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    ann(&app).await;
    let run = |title: &'static str, key: &'static str| {
        app.command_args([
            "notice:add",
            "--by",
            "Test",
            "--title",
            title,
            "--text",
            "Words.",
            "--once",
            key,
        ])
    };
    run("We move", "we-move")
        .await
        .assert_successful()
        .assert_error_output_contains("1 emails are on their way");
    assert_eq!(mailbox.open().await.len(), 1);
    app.travel(1.minutes());
    run("We move", "we-move")
        .await
        .assert_successful()
        .assert_error_output_contains("went out already");
    // Other words with the same key are a mistake.
    run("We stay", "we-move")
        .await
        .assert_failed()
        .assert_error_output_contains("Another notice went out with this key");
    run("We move", "We move")
        .await
        .assert_failed()
        .assert_error_output_contains("--once needs a short name");
    assert_eq!(count("notices").await, 1);
    assert_eq!(mailbox.open().await.len(), 0);
}

// Settings.

fn without_supplier() -> Application {
    app::testing::configure().with_envs(SETTINGS).create()
}

#[laravel::test(app = without_supplier)]
async fn without_a_supplier_nothing_is_kept_or_promised(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.connect("github", WORK).await;
    ann.get(DELETE).await.assert_ok().assert_dont_see("email you");
    ann.post(DELETE, &[]).await;
    assert_eq!(count("emails").await, 0);
    send_due().await.unwrap();
    app.post(REPORTS).await.assert_not_found();
    app.command_args(["notice:add", "--by", "Test", "--title", "A", "--text", "B"])
        .expects_confirmation("Show it to everyone?", true)
        .await
        .assert_successful()
        .assert_output_contains("No email is sent about it");
    assert_eq!(count("emails").await, 0);
    // A job without the settings would use up the key, and nobody would ever get the email.
    app.command_args([
        "notice:add",
        "--by",
        "Test",
        "--title",
        "A",
        "--text",
        "B",
        "--once",
        "a-b",
    ])
    .await
    .assert_failed()
    .assert_error_output_contains("Nothing was saved");
    assert_eq!(count("notices").await, 1);
}

fn only_the_log() -> Application {
    app::testing::configure()
        .with_envs(SETTINGS)
        .with_env("EMAIL_SUPPLIER", "log")
        .create()
}

#[laravel::test(app = only_the_log)]
async fn the_log_is_no_promise_either(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.connect("github", WORK).await;
    assert_eq!(count("emails").await, 2);
    send_due().await.unwrap();
    assert_eq!(waiting().await, 0);
    assert!(!app::emails::arrive().await.unwrap());
    ann.get(DELETE).await.assert_dont_see("email you");
    app.post(REPORTS).await.assert_not_found();
}

fn without_sign_in() -> Application {
    app::testing::configure().with_env("EMAIL_SUPPLIER", "smtp").create()
}

/// Without a way to sign in there's nothing of this, and settings for later stop nothing.
#[laravel::test(app = without_sign_in)]
async fn without_sign_in_there_is_no_email(app: Application) {
    app.get("/").await.assert_ok();
    for path in [REPORTS, "/account/reachable", "/account/notices"] {
        app.post(path).await.assert_not_found();
    }
    assert!(!app::emails::arrive().await.unwrap());
}

#[tokio::test]
async fn a_wrong_setting_stops_the_app_and_is_not_repeated() {
    let wrong = [
        (vec![("EMAIL_SUPPLIER", "pigeon")], "supplier"),
        (vec![("EMAIL_SUPPLIER", "sendgrid")], "key"),
        (
            vec![("EMAIL_SUPPLIER", "sendgrid"), ("EMAIL_KEY", "SECRET\u{7}SECRET")],
            "key",
        ),
        (
            vec![
                ("EMAIL_SUPPLIER", "sendgrid"),
                ("EMAIL_KEY", "SECRET"),
                ("EMAIL_HOST", "SECRET.example.com"),
            ],
            "host",
        ),
    ];
    for (settings, names) in wrong {
        let app = app::testing::configure()
            .with_envs(SETTINGS)
            .with_envs(settings)
            .create();
        let error = app.boot().await.unwrap_err();
        let said = format!("{error} {error:?}");
        assert!(said.contains(names), "{said}");
        assert!(!said.contains("SECRET") && !said.contains("pigeon"), "{said}");
    }
}

/// A backup from yesterday is restored: an email that was sent since then can come again, but none that is old.
#[laravel::test(app = create)]
async fn a_restored_backup_brings_back_no_old_emails(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    ann(&app).await;
    let person = id_of(ANN.email).await;
    let made: Timestamp = laravel::now().timestamp();
    audit::record_by_app(person, Action::PasskeyAdded).await.unwrap();
    app.travel((3 * 24).hours());
    assert_eq!(mailbox.open().await.len(), 0, "made at {made}");
    assert_eq!(waiting().await, 0);
}
