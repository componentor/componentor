//! The only way to become staff or stop being it (record 0003, Decision 49): someone with access to the server
//! runs one of these.

use laravel::console::{Console, command};
use laravel::str::Uuid;

use super::{Added, Standing};
use crate::people;
use crate::sign_in::one_line;

/// The longest name of who ran a command.
const NAME: usize = 100;

/// Make a person a member of Componentor's staff. They need a passkey or two-factor sign-in, for 7 days already.
#[command("staff:add")]
pub async fn add(
    /// The person's account ID, which is on their account page.
    person: Uuid,
    /// Who you are, for the list.
    #[arg(long)]
    by: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(by) = who_runs_it(&by, console) else {
        return Ok(1);
    };
    let problem = match super::add(person, &by).await? {
        Added::Done => {
            let who = people::find(person).await?;
            let who = who.map_or_else(String::new, |who| format!("{} ({})", who.name, who.email));
            console.success(format!(
                "{who} is staff now. Is that the right person? If not, use staff:remove."
            ));
            console.info("They are signed out everywhere, and must sign in with their passkey or second step to see the staff pages.");
            return Ok(0);
        }
        Added::Already => "This person is staff already.".to_owned(),
        Added::Nobody => "No account has that ID.".to_owned(),
        Added::Blocked => "This person’s account is blocked.".to_owned(),
        Added::Unprotected => "This person must add a passkey or turn on two-factor sign-in first.".to_owned(),
        Added::TooNew(until) => format!(
            "This person’s passkey or second step is less than 7 days old, so a login can still undo it. Try again after {} UTC.",
            until.strftime("%B %-d, %Y at %H:%M")
        ),
    };
    console.error(problem);
    Ok(1)
}

/// Stop a person from being a member of Componentor's staff.
#[command("staff:remove")]
pub async fn remove(
    /// The person's account ID. `staff:list` shows it.
    person: Uuid,
    /// Who you are, for the list.
    #[arg(long)]
    by: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(by) = who_runs_it(&by, console) else {
        return Ok(1);
    };
    if !super::remove(person, &by).await? {
        console.error("This person isn’t staff.");
        return Ok(1);
    }
    console.success("This person isn’t staff any more. The staff pages are closed to them from now on.");
    Ok(0)
}

/// Show who is a member of Componentor's staff.
#[command("staff:list")]
pub async fn list(console: &mut Console) -> laravel::Result<()> {
    let members = super::list().await?;
    if members.is_empty() {
        console.info("Nobody is staff yet. Use staff:add.");
        return Ok(());
    }
    for member in members {
        let who = people::find(member.person_id).await?;
        let who = who.map_or_else(String::new, |who| format!("{} ({})", who.name, who.email));
        let worth = match super::standing(member.person_id).await? {
            Some(Standing::Staff) | None => "",
            Some(Standing::Unprotected) => ". Closed: this person has no passkey or second step any more",
            Some(Standing::ProtectedAnew) => {
                ". Closed: their passkeys and second step were removed and set up again. If that was them, use staff:add again"
            }
        };
        console.line(format!(
            "{}  {who}, added {} UTC by {}{worth}",
            member.person_id,
            member.added_at.strftime("%Y-%m-%d %H:%M"),
            member.added_by
        ));
    }
    Ok(())
}

/// The name that someone gave with `--by`. Says it if it can’t be used.
pub fn who_runs_it(by: &str, console: &mut Console) -> Option<String> {
    let by = one_line(by);
    if by.is_empty() || by.chars().count() > NAME {
        console.error(format!("--by needs your name, with at most {NAME} characters."));
        return None;
    }
    Some(by)
}
