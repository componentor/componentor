//! Everything we store about a person, for "Download my data" (record 0003, Decisions 29 and 30).
//!
//! What protects the account is left out: hashes, keys and the secret of an authenticator app. The file
//! says so. Every new column with something about a person must be added here, or to the list of what is
//! left out in the test `every_column_is_in_the_file_or_left_out_on_purpose`.

use laravel::db::{self, Builder, col};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::audit::Action;
use crate::organizations::ownership;
use crate::session::now;
use crate::sign_in::Providers;
use crate::{bans, fair_names, people, second_step, terms};

const LEFT_OUT: &str = "Hashes, keys and the secret of an authenticator app aren't in this file, because they protect \
     the account. Neither is what a page remembers for a moment while you use it. Recent tries to sign in are \
     counted for 24 hours without anything that shows who tried. Which member of our staff did something is not in it \
     either, because that is about them. The same goes for who complained about a site name. If our staff looked at your \
     site names and did nothing, that isn't in the file. What we warned an account about, and decided, is only in the \
     file of its owners and admins. An organization's other members aren't in it, and neither is what we decided about \
     them, because that is about them. Of an organization that you can't open, because your account is blocked or has no \
     two-factor sign-in, the file has its name and your role, the invitations that you made or used, and \
     whether it needs an owner: if you're asked or said no, and when it will be deleted. What we decided about its \
     site names is in it only if your account is blocked and nobody else can answer.";

/// What staff can do to someone's account.
const BY_STAFF: [Action; 16] = [
    Action::PersonOpened,
    Action::PersonBlocked,
    Action::BlockLifted,
    Action::AppealRejected,
    Action::AppealGranted,
    Action::NamesWarned,
    Action::WarningEmailSent,
    Action::WarningEmailFailed,
    Action::NamesDecided,
    Action::OrganizationOpened,
    Action::ReservingStopped,
    Action::ReservingAllowed,
    Action::OwnershipOffered,
    Action::OwnershipOfferTakenBack,
    Action::OrganizationEndStarted,
    Action::OrganizationEndCalledOff,
];

#[derive(Debug, Serialize)]
pub struct Everything {
    about: &'static str,
    left_out: &'static str,
    made_at: Timestamp,
    person: Person,
    accounts: Vec<Account>,
    /// Invitations to organizations that you made or used. They are deleted when their 7 days are over.
    invitations: Vec<Invited>,
    /// Organizations of yours that need an owner who can act. It's deleted when they have one.
    organizations_that_need_an_owner: Vec<OwnerSearch>,
    /// When we stopped an organization from reserving site names. For its owners and admins.
    stopped_from_reserving_names: Vec<Stop>,
    /// Those of every account above that you can open.
    site_names: Vec<SiteName>,
    /// Sites that we run with those names, and those that we still have a backup of. What is on a site isn't here: it's
    /// in the site's own backup.
    sites: Vec<Site>,
    accepted_terms: Vec<terms::Accepted>,
    /// Addresses that aren't yours any more, and still hear for a while what happens to the account.
    former_addresses: Vec<FormerAddress>,
    /// Addresses that our emails don't get to.
    unreachable_addresses: Vec<UnreachableAddress>,
    /// Emails that wait, and those of the last 7 days. What they said is in `log`: we don't keep the text.
    emails: Vec<Email>,
    /// Which of our notices to everyone you have closed. The notices themselves aren't about you.
    closed_notices: Vec<ClosedNotice>,
    logins: Vec<Login>,
    passkeys: Vec<Passkey>,
    /// Nothing when it's off.
    two_factor_sign_in: Option<TwoFactor>,
    recovery_codes: Vec<RecoveryCode>,
    signed_in_browsers: Vec<Browser>,
    /// Every time the account was blocked, if we still keep it.
    blocks: Vec<Block>,
    /// Why our staff looked at the site names, if it led to a warning or to a block of you.
    site_name_reviews: Vec<Reviewed>,
    /// Every warning about site names, and every decision, if we still keep it.
    site_name_warnings: Vec<Decided>,
    /// Nothing for almost everyone.
    componentor_staff: Vec<Staff>,
    security_log: Vec<Entry>,
    /// When a member of our staff opened these details, or blocked the account. Without who it was.
    what_our_staff_did: Vec<ByStaff>,
}

#[derive(Debug, Serialize, db::FromRow)]
struct Block {
    id: Uuid,
    reason: String,
    #[serde(rename = "blocked_at")]
    banned_at: Timestamp,
    #[serde(rename = "your_appeal")]
    appeal: Option<String>,
    appealed_at: Option<Timestamp>,
    #[serde(rename = "our_answer")]
    appeal_answer: Option<String>,
    #[serde(rename = "answered_at")]
    appeal_decided_at: Option<Timestamp>,
    #[serde(rename = "why_it_was_lifted")]
    lift_reason: Option<String>,
    lifted_at: Option<Timestamp>,
}

#[derive(Debug, Serialize, db::FromRow)]
struct Invitation {
    id: Uuid,
    #[serde(rename = "organization_id")]
    account_id: Uuid,
    role: String,
    #[serde(skip)]
    invited_by: Uuid,
    created_at: Timestamp,
    expires_at: Timestamp,
    #[serde(skip)]
    used_by: Option<Uuid>,
    used_at: Option<Timestamp>,
}

#[derive(Debug, Serialize)]
struct Invited {
    #[serde(flatten)]
    invitation: Invitation,
    /// Otherwise somebody else did. Who that was is about them.
    you_made_it: bool,
    you_used_it: bool,
}

#[derive(Debug, Serialize)]
struct OwnerSearch {
    organization_id: Uuid,
    /// Only those who belonged to it before that can be the owner.
    we_began_to_ask_at: Timestamp,
    /// Nothing if you aren't asked now.
    you_can_answer_until: Option<Timestamp>,
    /// Only kept until it's decided that the organization will be deleted.
    you_said_no: bool,
    /// Nothing if that isn't decided. It can take longer, but not shorter.
    will_be_deleted_at: Option<Timestamp>,
}

impl From<ownership::Mine> for OwnerSearch {
    fn from(mine: ownership::Mine) -> Self {
        Self {
            organization_id: mine.account_id,
            we_began_to_ask_at: mine.asked_at,
            you_can_answer_until: mine.asked_until,
            you_said_no: mine.said_no,
            will_be_deleted_at: mine.end.map(|end| end.at),
        }
    }
}

#[derive(Debug, Serialize, db::FromRow)]
struct Stop {
    id: Uuid,
    #[serde(rename = "organization_id")]
    account_id: Uuid,
    reason: String,
    stopped_at: Timestamp,
    #[serde(rename = "your_appeal")]
    appeal: Option<String>,
    appealed_at: Option<Timestamp>,
    #[serde(rename = "our_answer")]
    appeal_answer: Option<String>,
    #[serde(rename = "answered_at")]
    appeal_decided_at: Option<Timestamp>,
    #[serde(rename = "why_it_was_lifted")]
    lift_reason: Option<String>,
    lifted_at: Option<Timestamp>,
}

#[derive(Debug, Serialize, db::FromRow)]
struct Review {
    id: Uuid,
    account_id: Uuid,
    listed_at: Timestamp,
    closed_at: Option<Timestamp>,
    #[serde(rename = "how_many_names_when_it_was_closed")]
    names_then: Option<i64>,
    /// Empty unless it led to a block and was closed because all was well with the names.
    #[serde(rename = "why_it_was_closed")]
    reason: Option<String>,
    /// The ID of the block that it led to, if that was yours.
    #[serde(rename = "block_id")]
    ban_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
struct Reviewed {
    #[serde(flatten)]
    review: Review,
    signs: Vec<Sign>,
}

#[derive(Debug, Serialize, db::FromRow)]
struct Sign {
    #[serde(skip)]
    review_id: Uuid,
    sign: String,
    names: i64,
    accounts: Option<i64>,
    times: Option<i64>,
    seen_at: Timestamp,
}

#[derive(Debug, Serialize, db::FromRow)]
struct Case {
    id: Uuid,
    account_id: Uuid,
    review_id: Option<Uuid>,
    #[serde(skip)]
    complaint_id: Option<Uuid>,
    #[serde(rename = "why_we_warned_you")]
    reason: Option<String>,
    warned_at: Option<Timestamp>,
    #[serde(rename = "we_emailed_you_at")]
    email_sent_at: Option<Timestamp>,
    #[serde(rename = "our_email_failed_at")]
    email_failed_at: Option<Timestamp>,
    #[serde(rename = "you_first_saw_it_at")]
    seen_at: Option<Timestamp>,
    #[serde(rename = "your_14_days_started_at")]
    starts_at: Option<Timestamp>,
    #[serde(rename = "your_answer")]
    answer: Option<String>,
    answered_at: Option<Timestamp>,
    #[serde(rename = "why_we_decided_so")]
    decision_reason: Option<String>,
    decided_at: Option<Timestamp>,
    #[serde(rename = "your_appeal")]
    appeal: Option<String>,
    appealed_at: Option<Timestamp>,
    #[serde(rename = "our_answer_to_the_appeal")]
    appeal_answer: Option<String>,
    appeal_decided_at: Option<Timestamp>,
}

#[derive(Debug, Serialize)]
struct Decided {
    #[serde(flatten)]
    case: Case,
    /// That there was a complaint. Who complained is about them.
    somebody_complained: bool,
    names: Vec<CaseName>,
}

#[derive(Debug, Serialize, db::FromRow)]
struct CaseName {
    #[serde(skip)]
    case_id: Uuid,
    #[serde(rename = "id")]
    site_name_id: Uuid,
    name: String,
    #[serde(rename = "decision")]
    outcome: Option<String>,
    #[serde(rename = "why_it_was_undone")]
    undo_reason: Option<String>,
    undone_at: Option<Timestamp>,
}

#[derive(Debug, Serialize, db::FromRow)]
struct Staff {
    id: Uuid,
    added_at: Timestamp,
    removed_at: Option<Timestamp>,
}

#[derive(Debug, Serialize, db::FromRow)]
struct ByStaff {
    happened_at: Timestamp,
    #[serde(rename = "what_happened")]
    action: String,
}

#[derive(Debug, Serialize, db::FromRow)]
struct Person {
    id: Uuid,
    name: String,
    #[serde(rename = "contact_email")]
    email: String,
    created_at: Timestamp,
    last_signed_in_at: Timestamp,
    #[serde(rename = "times_other_browsers_were_signed_out")]
    session_round: i64,
    #[serde(rename = "got_first_passkey_or_second_step_at")]
    protected_since: Option<Timestamp>,
    /// Nothing unless someone asked for it.
    #[serde(rename = "account_will_be_deleted_at")]
    delete_at: Option<Timestamp>,
    /// Since when nothing opens this account, because its last login was deleted at the provider.
    no_way_in_since: Option<Timestamp>,
    /// When you were told that nobody uses this account. A sign-in clears it.
    told_unused_at: Option<Timestamp>,
}

#[derive(Debug, Serialize, db::FromRow)]
struct Account {
    id: Uuid,
    kind: String,
    name: String,
    created_at: Timestamp,
    /// Since when an organization asks its members for it.
    #[serde(rename = "members_need_two_factor_sign_in_since")]
    two_factor_since: Option<Timestamp>,
    your_role: String,
    member_since: Timestamp,
}

#[derive(Debug, Serialize, db::FromRow)]
struct SiteName {
    id: Uuid,
    name: String,
    account_id: Option<Uuid>,
    reserved_at: Timestamp,
    released_at: Option<Timestamp>,
    /// The ID of the decision in which our staff released it.
    #[serde(rename = "released_by_our_staff_in")]
    released_in: Option<Uuid>,
    /// The ID of the decision in which our staff froze it.
    #[serde(rename = "frozen_by_our_staff_in")]
    frozen_in: Option<Uuid>,
    /// The ID of the decision whose appeal we haven't answered. Nobody else can have the name before that.
    #[serde(rename = "waits_for_our_answer_to_the_appeal_in")]
    appealed_in: Option<Uuid>,
    /// Then nobody else can have it for a year after it's released.
    had_site: bool,
}

#[derive(Debug, Serialize, db::FromRow)]
struct Site {
    id: Uuid,
    name: String,
    account_id: Option<Uuid>,
    title: String,
    language: String,
    /// `runs`, `stopped` or `gone`, as somebody of the account chose.
    #[serde(rename = "should_be")]
    wish: String,
    /// How it was when we last looked.
    #[serde(rename = "was")]
    state: Option<String>,
    made_at: Timestamp,
    changed_at: Timestamp,
    deleted_at: Option<Timestamp>,
}

#[derive(Debug, Serialize, db::FromRow)]
struct FormerAddress {
    address: String,
    until: Timestamp,
}

#[derive(Debug, Serialize, db::FromRow)]
struct UnreachableAddress {
    address: String,
    since: Timestamp,
}

#[derive(Debug, Serialize, db::FromRow)]
struct Email {
    address: String,
    kind: String,
    made_at: Timestamp,
    sent_at: Option<Timestamp>,
}

#[derive(Debug, Serialize, db::FromRow)]
struct ClosedNotice {
    notice_id: Uuid,
    closed_at: Timestamp,
}

#[derive(Debug, Serialize, db::FromRow)]
struct Login {
    id: Uuid,
    provider: String,
    #[serde(rename = "your_id_there")]
    provider_user_id: String,
    email: Option<String>,
    email_verified: bool,
    connected_at: Timestamp,
}

#[derive(Debug, Serialize, db::FromRow)]
struct Passkey {
    id: Uuid,
    name: String,
    added_at: Timestamp,
    last_used_at: Option<Timestamp>,
    #[serde(rename = "times_used_as_the_device_counts")]
    counter: i64,
}

#[derive(Debug, Serialize, db::FromRow)]
struct TwoFactor {
    turned_on_at: Timestamp,
    app_added_at: Option<Timestamp>,
    app_last_used_at: Option<Timestamp>,
}

#[derive(Debug, Serialize, db::FromRow)]
struct RecoveryCode {
    id: Uuid,
    used_at: Option<Timestamp>,
}

#[derive(Debug, Serialize, db::FromRow)]
struct Browser {
    id: Uuid,
    browser: String,
    system: String,
    signed_in_with: Option<String>,
    started_at: Timestamp,
    last_used_at: Timestamp,
}

#[derive(Debug, Serialize, db::FromRow)]
struct Entry {
    id: Uuid,
    happened_at: Timestamp,
    #[serde(rename = "what_happened")]
    action: String,
    #[serde(rename = "with")]
    provider: Option<String>,
    #[serde(rename = "id_of_what_it_was_done_to")]
    target_id: Option<Uuid>,
    ip_address: Option<String>,
}

/// Everything about a person, or nothing if they are gone.
pub async fn everything(person: Uuid, providers: &Providers) -> laravel::Result<Option<Everything>> {
    let Some(who) = from("people")
        .filter(col("id").eq(person))
        .select([
            "id",
            "name",
            "email",
            "created_at",
            "last_signed_in_at",
            "session_round",
            "protected_since",
            "delete_at",
            "no_way_in_since",
            "told_unused_at",
        ])
        .first()
        .await?
    else {
        return Ok(None);
    };
    let accounts: Vec<Account> = from("memberships")
        .join("accounts", col("accounts.id").eq(col("memberships.account_id")))
        .filter(col("memberships.person_id").eq(person))
        .order_by(col("accounts.created_at"))
        .select([
            col("accounts.id").alias("id"),
            col("accounts.kind").alias("kind"),
            col("accounts.name").alias("name"),
            col("accounts.created_at").alias("created_at"),
            col("accounts.two_factor_since").alias("two_factor_since"),
            col("memberships.role").alias("your_role"),
            col("memberships.created_at").alias("member_since"),
        ])
        .get()
        .await?;
    // As on the pages: a blocked person has lost their organizations, and some open only with two-factor sign-in.
    let is_blocked = bans::is_blocked(person).await?;
    let has_two_factor = second_step::is_on(person).await?;
    let can_open = |account: &&Account| {
        account.kind == people::PERSONAL || !is_blocked && (account.two_factor_since.is_none() || has_two_factor)
    };
    let account_ids: Vec<Uuid> = accounts.iter().filter(can_open).map(|account| account.id).collect();
    // A warning is for those who can answer it.
    let may_answer = fair_names::answers_for(person).await?;
    // Those that are free again may wait for the hourly clean-up. They're still stored.
    let site_names = from("site_names")
        .filter(col("account_id").is_in(account_ids.clone()))
        .select([
            "id",
            "name",
            "account_id",
            "reserved_at",
            "released_at",
            "released_in",
            "frozen_in",
            "appealed_in",
            "had_site",
        ])
        .order_by(col("name"))
        .get()
        .await?;
    let sites = from("hosted_sites")
        .filter(col("account_id").is_in(account_ids.clone()))
        .select([
            "id",
            "name",
            "account_id",
            "title",
            "language",
            "wish",
            "state",
            "made_at",
            "changed_at",
            "deleted_at",
        ])
        .order_by(col("name"))
        .get()
        .await?;
    let mut logins: Vec<Login> = of("identities", person)
        .select([
            "id",
            "provider",
            "provider_user_id",
            "email",
            "email_verified",
            "connected_at",
        ])
        .order_by(col("connected_at"))
        .order_by(col("id"))
        .get()
        .await?;
    for login in &mut logins {
        login.provider = providers.name(&login.provider);
    }

    let searches = ownership::of_member(person).await?;
    Ok(Some(Everything {
        about: "Everything that componentor.com stores about you. Times are in UTC.",
        left_out: LEFT_OUT,
        made_at: now(),
        person: who,
        accounts,
        invitations: invitations(person).await?,
        organizations_that_need_an_owner: searches.into_iter().map(OwnerSearch::from).collect(),
        stopped_from_reserving_names: from("reserving_stops")
            .filter(col("account_id").is_in(may_answer.clone()))
            .select([
                "id",
                "account_id",
                "reason",
                "stopped_at",
                "appeal",
                "appealed_at",
                "appeal_answer",
                "appeal_decided_at",
                "lift_reason",
                "lifted_at",
            ])
            .order_by(col("id"))
            .get()
            .await?,
        site_names,
        sites,
        accepted_terms: terms::accepted(person).await?,
        former_addresses: of("former_addresses", person)
            .select(["address", "until"])
            .order_by(col("address"))
            .get()
            .await?,
        unreachable_addresses: of("unreachable_addresses", person)
            .select(["address", "since"])
            .order_by(col("address"))
            .get()
            .await?,
        emails: of("emails", person)
            .select(["address", "kind", "made_at", "sent_at"])
            .order_by(col("id"))
            .get()
            .await?,
        closed_notices: of("closed_notices", person)
            .select(["notice_id", "closed_at"])
            .order_by(col("closed_at"))
            .order_by(col("notice_id"))
            .get()
            .await?,
        logins,
        passkeys: of("passkeys", person)
            .select(["id", "name", "added_at", "last_used_at", "counter"])
            .order_by(col("added_at"))
            .get()
            .await?,
        two_factor_sign_in: of("second_steps", person)
            .select(["turned_on_at", "app_added_at", "app_last_used_at"])
            .first()
            .await?,
        recovery_codes: of("recovery_codes", person)
            .select(["id", "used_at"])
            .order_by(col("id"))
            .get()
            .await?,
        // Those that have ended may wait for the hourly clean-up. They're still stored.
        signed_in_browsers: of("sessions", person)
            .select([
                "id",
                "browser",
                "system",
                "signed_in_with",
                "started_at",
                "last_used_at",
            ])
            .order_by(col("started_at"))
            .get()
            .await?,
        blocks: of("bans", person)
            .select([
                "id",
                "reason",
                "banned_at",
                "appeal",
                "appealed_at",
                "appeal_answer",
                "appeal_decided_at",
                "lift_reason",
                "lifted_at",
            ])
            .order_by(col("banned_at"))
            .order_by(col("id"))
            .get()
            .await?,
        site_name_reviews: reviews(person, &may_answer).await?,
        site_name_warnings: cases(&may_answer).await?,
        componentor_staff: of("staff", person)
            .select(["id", "added_at", "removed_at"])
            .order_by(col("added_at"))
            .order_by(col("id"))
            .get()
            .await?,
        security_log: of("audit_log", person)
            .select(["id", "happened_at", "action", "provider", "target_id", "ip_address"])
            .order_by(col("happened_at"))
            .order_by(col("id"))
            .get()
            .await?,
        what_our_staff_did: from("audit_log")
            .filter(
                col("target_id").is_in([&[person], &may_answer[..]].concat())
                    & col("action").is_in(BY_STAFF.map(Action::as_str)),
            )
            .select(["happened_at", "action"])
            .order_by(col("happened_at"))
            .order_by(col("id"))
            .get()
            .await?,
    }))
}

async fn invitations(person: Uuid) -> laravel::Result<Vec<Invited>> {
    let invitations: Vec<Invitation> = from("invitations")
        .filter(col("invited_by").eq(person) | col("used_by").eq(person))
        .select([
            "id",
            "account_id",
            "role",
            "invited_by",
            "created_at",
            "expires_at",
            "used_by",
            "used_at",
        ])
        .order_by(col("id"))
        .get()
        .await?;
    Ok(invitations
        .into_iter()
        .map(|invitation| Invited {
            you_made_it: invitation.invited_by == person,
            you_used_it: invitation.used_by == Some(person),
            invitation,
        })
        .collect())
}

/// Those that led to a warning, or to a block of this person (Decision 29). That another owner of an organization was
/// blocked is nobody else's business.
async fn reviews(person: Uuid, accounts: &[Uuid]) -> laravel::Result<Vec<Reviewed>> {
    let blocks: Vec<Uuid> = of("bans", person).pluck("id").await?;
    let warned = from("name_cases").filter(col("name_cases.review_id").eq(col("name_reviews.id")));
    let mut reviews: Vec<Review> = from("name_reviews")
        .filter(col("account_id").is_in(accounts.to_vec()))
        .filter(col("ban_id").is_in(blocks.clone()) | db::exists(warned))
        .select([
            "id",
            "account_id",
            "listed_at",
            "closed_at",
            "names_then",
            "reason",
            "ban_id",
        ])
        .order_by(col("id"))
        .get()
        .await?;
    for review in &mut reviews {
        review.ban_id = review.ban_id.filter(|block| blocks.contains(block));
    }
    let ids: Vec<Uuid> = reviews.iter().map(|review| review.id).collect();
    let signs: Vec<Sign> = from("name_review_signs")
        .filter(col("review_id").is_in(ids))
        .select(["review_id", "sign", "names", "accounts", "times", "seen_at"])
        .order_by(col("sign"))
        .get()
        .await?;
    let mut reviews: Vec<_> = reviews
        .into_iter()
        .map(|review| Reviewed {
            review,
            signs: Vec::new(),
        })
        .collect();
    for sign in signs {
        if let Some(one) = reviews.iter_mut().find(|one| one.review.id == sign.review_id) {
            one.signs.push(sign);
        }
    }
    Ok(reviews)
}

async fn cases(accounts: &[Uuid]) -> laravel::Result<Vec<Decided>> {
    let cases: Vec<Case> = from("name_cases")
        .filter(col("account_id").is_in(accounts.to_vec()))
        .select([
            "id",
            "account_id",
            "review_id",
            "complaint_id",
            "reason",
            "warned_at",
            "email_sent_at",
            "email_failed_at",
            "seen_at",
            "starts_at",
            "answer",
            "answered_at",
            "decision_reason",
            "decided_at",
            "appeal",
            "appealed_at",
            "appeal_answer",
            "appeal_decided_at",
        ])
        .order_by(col("id"))
        .get()
        .await?;
    let ids: Vec<Uuid> = cases.iter().map(|case| case.id).collect();
    let names: Vec<CaseName> = from("name_case_names")
        .filter(col("case_id").is_in(ids))
        .select(["case_id", "site_name_id", "name", "outcome", "undo_reason", "undone_at"])
        .order_by(col("name"))
        .get()
        .await?;
    let mut cases: Vec<_> = cases
        .into_iter()
        .map(|case| Decided {
            somebody_complained: case.complaint_id.is_some(),
            case,
            names: Vec::new(),
        })
        .collect();
    for name in names {
        if let Some(one) = cases.iter_mut().find(|one| one.case.id == name.case_id) {
            one.names.push(name);
        }
    }
    Ok(cases)
}

fn of(table: &str, person: Uuid) -> Builder {
    from(table).filter(col("person_id").eq(person))
}

fn from(table: &str) -> Builder {
    db::table(table).use_write_connection()
}
