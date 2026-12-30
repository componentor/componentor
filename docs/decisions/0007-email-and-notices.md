# 0007: Email and notices

- **Status:** Approved by the founder on 2026-12-23, with SendGrid as the provider instead of the one we recommended. The email plugin is built (see [As built](#as-built)), and no app uses it yet. Nothing else here is built.
- **Date:** 2026-12-23
- **Scope:** What componentor.com must be able to tell people who have an account, and two promises that depend on it: deleting unused accounts, and deleting people again after a backup is restored. The plugin that sends it is the same one that sites use (0001, Decision 85), but which emails a site sends is not part of this.

**How to read it:** Every decision has its reason, and an alternative where there is a real one. **Verified** claims were found on the provider's own pages through a web search on 2026-12-23. **Unverified** ones must be checked before we sign up.

**In short:** we send a few plain emails about the account, through SendGrid. Important news also stands in the account itself. Sign-in on componentor.com doesn't open before this works, because the terms and the privacy policy promise it.

---

## Decided earlier

- Email is only about the account and what is reserved. Marketing would need a separate yes (0003, Decision 30).
- Every change to how someone signs in is emailed once we can, and so is the start of the safety period (0003, Decisions 44 and 46).
- The terms promise 30 days' notice of important changes, by email and in the account.
- An account that nobody has signed in to for 24 months is deleted, 30 days after an email.
- After a restored backup, accounts that were deleted since are deleted again.

## Sending email

1. **SendGrid sends it (decided by the founder).** It belongs to Twilio, an American company, and we call it over HTTPS. The framework has no adapter for it, so our email plugin gets one. Our recommendation was Scaleway, a French company.

   | What it means | |
   |---|---|
   | Price | a free trial for 60 days with 100 emails a day, then from $19.95 a month for 50,000 (verified) |
   | Where the data is | in the USA. Keeping it in the EU takes the Pro plan, from $89.95 a month, with an address of our own for sending (verified) |
   | How long it's kept | the text up to 3 days, addresses up to 37 days, random samples 7 days, records of what was sent up to a year. The list of addresses that can't be reached stays until we remove them (verified) |
   | The agreement | their data protection addendum is part of the terms, with the EU's standard contractual clauses for SendGrid (verified). It also lets Twilio use the emails for purposes of its own, such as stopping misuse and improving its services (verified) |
   | The key | can be limited to sending email (verified) |

   - **The cheapest paid plan is enough,** and the privacy policy says that the data goes to the USA. The address we call is a setting, so moving to their EU service later needs no change in the code.
   - **The trial starts when we sign up,** so we do that when the rest works, not before.
   - **When an account is deleted,** its addresses must also leave SendGrid's list of addresses that can't be reached. That takes a second key that can do only this. **Unverified:** that a key can be limited that far.
2. **The email plugin sends it (decided by the founder; 0001, Decision 85).** It's a package of its own with several suppliers, and which one is a setting. Nothing else in the app knows who sends. It begins with SendGrid, SMTP, and one that only writes to the log.
3. **Who it's from:** `Componentor <account@componentor.com>`. Answers go to our contact address, which someone reads.
4. **Only to addresses that Google, GitHub or Apple has confirmed** and that belong to an account. Nobody can make us write to an address they typed in.
5. **No tracking.** No hidden pictures, and no links that count clicks. SendGrid can do both, so every email says no to it, whatever the settings of our account there are.
6. **No email signs anyone in.** Links go to ordinary pages, where the person signs in as usual. *Why:* then a stolen or forwarded email opens nothing, and we can say that we never ask for a code by email.
7. **What happened and its email are saved together,** in one database transaction, and sent right after. If the provider is down, we try again for 3 days. The email is deleted from our database when it's sent or given up.
8. **An email that can't be delivered** is marked on the account, which then asks for another address at the next visit. SendGrid tells us by calling an address of ours, and signs each call. We check the signature, and believe nothing without it.

## What we send

9. **These, and no others:**

   | Email | Sent to |
   |---|---|
   | A login, passkey, authenticator app or set of recovery codes was added or removed | every address of the account |
   | The safety period has started | every address of the account |
   | The account will be deleted, will be kept after all, or is deleted | every address of the account |
   | The account has not been used for a long time | the contact address |
   | The contact address was changed | the old and the new one |
   | Important changes to the terms, the privacy policy or the service | the contact address |
   | *Approved on 2026-12-23:* you are asked to be the owner of an organization, because no owner can act (0003, step 9) | the contact address of each member who is asked |
   | *Approved on 2026-12-23:* an organization you belong to will be deleted, because nobody wants to own it (0003, step 9) | the contact address of each member who isn't blocked |

   - **They can't be switched off,** because all of them are about the account's safety or an agreement.
   - **Several changes within 10 minutes** become one email, except the first one, which goes at once.
   - **An email never says more than needed:** what happened, when, and what to do if it wasn't you. No IP address.
   - **English first.** Other languages come when the website has them.

## Notices in the account

10. **A notice to everyone** has a title, a text, a date and a link. It stands at the top of every account page until the person closes it, and stays in a list afterwards.
    - It is made with a command on the server, which shows the text and the number of people before anything is sent. *Alternative:* a page for staff. That can come with the staff pages.
    - An email about the same goes out at the same time.
11. **New terms** have a date they start to apply, at least 30 days ahead. The notice links to the new text and to what has changed. Someone who doesn't agree can delete the account before then.

## Unused accounts

12. **24 months without a sign-in,** counted from the last sign-in or the last visit while signed in.
    - **30 days before,** the contact address gets an email. One sign-in is enough to keep the account.
    - **No email, no deletion.** The 30 days start only when the provider has accepted the email. If sending is broken, nobody is deleted.
    - An account that pays, or that is the only owner of an organization with other members, isn't deleted this way.
    - The first one can come 24 months after sign-in opens. It's built now anyway, so that the promise doesn't depend on somebody remembering it.

## After a restored backup

13. **A list of deleted accounts is kept outside the database.** It has only the account's internal ID and the day, no name and no address, and each line is deleted after 13 months. *Why:* the backups last 12 months, and a list inside the database would be turned back together with it.
    - **The app looks at the list by itself,** at every start and once an hour, and deletes whoever is back. So nobody has to remember it on a bad day.
    - **The line is written after the deletion is final,** and is tried again until it succeeds. The other way round, a deletion that failed could later delete someone who still has an account.
    - The policy gets a line about this list.

## Order

14. **Build it in this order,** each step tested on all four databases:
    1. Notices, and deleting again after a backup. They need no provider.
    2. The email plugin and the emails, with the supplier that only writes to the log. Everything can be tried locally.
    3. Unused accounts.
    4. SendGrid and SMTP, and a test to a real mailbox.
15. **Sign-in opens after step 4,** and after accounts can be blocked (0003, step 10).

## What the founder must do

- Make an account at the provider for the company, and accept its terms and data processing agreement.
- Agree to the records it needs at our domain, so that others can't send in our name.

## Answered by the founder

On 2026-12-23:

1. **SendGrid** instead of Scaleway (Decision 1).
2. **`account@componentor.com`** is the sender (Decision 3).
3. **Sign-in waits** on componentor.com until all this works (Decision 15).

4. **Sending email is a plugin of its own,** with several suppliers (Decision 2).

## As built

**Not yet seen by the founder.** This is what the record didn't settle, as it was built on 2026-12-23. Steps 1 to 3 of Decision 14 are built. Of step 4, SendGrid is tried: on 2026-12-23 it accepted three of our emails through the plugin, and they landed in a real inbox. SMTP is only tried against stand-ins. What is left is in "The account at SendGrid".

### The email plugin

In `plugins/email`.

- **In a site it runs in the sandbox** (since 2026-12-28, 0018 step 5). The site opens the connections and puts in the keys, and the same code does the rest.
- **The tests call no real supplier.** They use stand-ins on the same computer.
- **It doesn't use Laravel.** It has its own small message, and its own way to send. *Why:* a sandboxed plugin has no framework, and what isn't there can't be reached. The framework's email type also gets a new ID each time it's made and can't be kept in a database, and its answer can't say "try again in 10 minutes".
- **Three answers, the same from all suppliers:** accepted, try again later, or refused for good. A wrong key or a sender that isn't verified means "try again", because the email itself is fine and shouldn't be lost while someone puts it right.
- **An answer never has text from the supplier in it,** only a reason from a fixed list and a number. So it can't hold a key, an address or a part of the email.
- **An email can come twice in one case:** when the connection is cut after the supplier has it but before we hear so. The answer says that this may have happened. SendGrid documents no way to say that it's the same email. *Alternative:* never try again then, which could lose a warning about someone's account.
- **One person per email, no attachments, at most 1 MB, and always a plain text version.**
- **Addresses:** the domain can be in any language. The part before the `@` must be plain letters, digits and signs (ASCII).
- **Failed deliveries:** a signed report is taken for 25 hours after it was signed. *Why:* SendGrid tries for up to 24 hours, and its pages don't say whether it signs again each time. A copy sent again by someone else changes nothing if the app remembers each event's ID that long, which it must do. The signature is SendGrid's own (ECDSA P-256), which a quantum computer could break, like those in 0001, Decision 51 that are outside our control.
- **When an account is deleted,** its address is removed from four of SendGrid's lists: bounced, blocked, invalid and spam reports. There is a separate permission for deleting from each of them (verified), so the second key can have only those. That such a key can be made is still **unverified**.
- **SMTP** always uses TLS and checks the certificate. Only in development, and only to the same computer, can it go without. It takes the ports 465, 587, 2525 and 25, so that the setting can't be used to try other services. It signs in with a name and password, not with OAuth.
- **The supplier that only writes to the log says "accepted", but it also says that it delivers nothing.** Whatever depends on someone having been told, such as deleting unused accounts (Decision 12), must look at that.
- **To add a supplier:** one file, one line in the list, and its hosts in `plugin.json`, because an administrator approves those.
- **For the plugin sandbox:** SMTP needs a connection from the host that can be turned into TLS midway, with the certificate checked by the host. The plugin's README has the list.

### Notices (Decisions 10 and 11)

In `crates/control-plane/src/notices`.

- **`notice:add`** takes `--title`, `--text`, `--link` and `--by`, and for new terms `--applies` and `--changes` too. It shows everything with the number of people, and saves only after a yes. A script that can't answer saves nothing, unless it has `--once` with a key such as `counting-2026-12`, which counts as the yes. The key becomes the notice's ID, which is unique in the database, so the notice and its emails go out once, however often the same command runs. The same key with other words is refused, and so is a job without a supplier that delivers. `notice:list` lists them.
- **A notice can't be changed or taken back.** A second one corrects the first. *Why:* people may have read it, and may have it in an email.
- **New terms apply from midnight UTC** on their day, which must be at least 30 whole days away. A notice about them can't leave out the links to the new text and to what has changed.
- **Whoever makes an account later** doesn't see older notices at the top, because they began with what applied by then. The list has them.
- **People who are blocked** see and close notices too, because new terms apply to them as well.
- **Nothing makes anyone accept new terms.** The page says that they can delete the account before that day.

### Deleting again after a restored backup (Decision 13)

In `crates/control-plane/src/deleted`.

- **The list is a folder,** `DELETED_ACCOUNTS_DIR`, or `storage/app/deleted-accounts`. It has one small file per account: the name is the ID, and the text is the day and a signature. *Why:* several copies of the app can share the folder without writing to the same file.
- **The database has the same list,** saved together with the deletion. *Why:* the app can then add what is missing in the folder, after a crash or when the folder is lost. And copies with a folder each learn from each other.
- **Only what we signed counts.** The signature uses `APP_KEY`, so a file that something else wrote, or that was changed, deletes nobody. The app also refuses a day before the account was made.
- **When something is wrong** with the folder, the log says so every hour, and so does the staff page. A missing folder is made again and deletes nobody. When it's new, the log warns, because the app can't tell a lost folder from the first start.
- **The only owner of an organization** isn't deleted again, and the log and the staff page say so.
- **No email about it.** The person was told the first time.
- **What the person who runs the server must do:** put the folder on a disk that stays when the app is replaced, and never restore an older copy of it together with the database. The app can't check that. After a restore, start the app, and look at the staff page.

### Emails (Decisions 3 to 9)

In `crates/control-plane/src/emails`.

- **"Every address" is more than the addresses of today.** It's the contact address, the verified address of each login, and each address that left the account in the last 30 days. *Why:* a thief could otherwise take the owner's login or address off the account first, and do the rest in silence. *The price:* a thief who is thrown out also hears for 30 days that something changed, but not what the owner's addresses are. *Alternative:* tell only addresses that were there before. But the oldest login can be the thief's.
- **The first email goes at once.** What happens in the 10 minutes after it becomes one email, and so on. The email about a finished deletion never waits, and has what else hadn't been told.
- **What it never has:** a name, another address, an IP address, a picture, or a link that does something. It says what happened and when, what to do if it wasn't you, and leads to ordinary pages.
- **The two about organizations (approved on 2026-12-23)** don't have the organization's name, because its owner chose it and could write anything there. They don't say that somebody is blocked either. They lead to the organization's page, which has the name. Like the others, they are written when they are sent, so nobody is asked about something that is over.
- **Trying again:** after 1, 5, 15, 30, 60, 120 and 240 minutes, and then every 6 hours. If the supplier asks for more, that counts. After 3 days the email is given up, and the log says so. The text is deleted when the email is sent, refused or given up.
- **Several copies of the app** can send. One claims an email for 5 minutes. If it stops in that time after the supplier took the email, another copy sends it again. That is the second case in which an email can come twice.
- **After a restored backup,** an email from the last 3 days can come again.
- **For 7 days we remember** which address got an email, without its text. *Why:* the supplier may say days later that it didn't arrive.
- **An email that can't be delivered** marks the address when the address is the problem, or when the person marked it as spam. Then we don't write there any more. If it's the contact address, every page asks for another one, with a button for "it works now". When an email was blocked for another reason, only the log says so.
- **The address for the supplier's calls** is `/email/reports`. It exists only when the supplier and its key for that are set up.
- **After a deletion,** we keep the addresses until the last email is sent and the supplier has forgotten them, about 3 days and at most 10. If somebody has made a new account with the address by then, the supplier isn't asked.
- **An empty account that goes** because its login was connected to another one (0003, Decision 41) is told as deleted.
- **Settings:** `EMAIL_SUPPLIER`, and `EMAIL_` with the name of each setting. A wrong one stops the app at the start, without repeating the value. Without a supplier nothing is saved or sent, and no page promises an email. Without a sign-in provider none of this exists.
- **Warnings about site names** are still written by hand (0003, Decision 51), and there is no email about blocks. Decision 9 doesn't list them.

### The account at SendGrid

Several websites can send from one account, and then they share its lists and settings. We plan for that. So:

- **`EMAIL_SUPPRESSION_KEY` stays empty.** The lists of addresses that bounced or complained belong to the whole account, and taking an address off them could make another website write to someone who asked it not to. *The price:* after a deletion the supplier isn't asked to forget the address, and "it works now" lifts only our own mark. If the supplier still refuses the address, the account asks for another one again. A person can remove an address by hand. *Alternative:* a subuser of our own, which has its own lists, but needs a dearer plan.
- **Reports come for every website of the account.** We read only those with an ID of ours, and keep nothing of the rest.
- **Tracking** is on for the account, so each email of ours turns it off.
- **Left before sign-in opens:** a key for the live website that may only send, the signed reports, and the agreement about data.

### Unused accounts (Decision 12)

In `crates/control-plane/src/unused.rs`.

- **24 months are 731 days here, and 14 days more,** because a browser can stay signed in that long without a new sign-in. So we need to note no visits.
- **The 30 days start** when a supplier that delivers has accepted the email. If it says later that the email didn't arrive, for whatever reason, they stop. A new email can go out after a week, but not to an address that doesn't work. Such an account isn't deleted.
- **A sign-in wins** until the moment the account is deleted. Getting past the first of two steps also counts.
- **When the app was away for more than 30 minutes,** everyone who waits gets a new email and another 30 days. *Why:* nobody could sign in then. And after a restored backup, sign-ins may be missing.
- **Accounts that pay** don't exist yet. There is one place for the exception.
- **At most 200 such emails an hour,** so that a supplier with a daily limit has room for warnings.

## Sources

- SendGrid: [prices](https://www.twilio.com/en-us/products/email-api/pricing), [data in the EU](https://www.twilio.com/docs/sendgrid/data-residency/faq), [how long data is kept](https://help.twilio.com/articles/4410585868443-Data-Retention-and-Deletion-in-Twilio-Products), [data protection addendum](https://www.twilio.com/en-us/legal/data-protection-addendum), [what a key may do](https://www.twilio.com/docs/sendgrid/api-reference/api-key-permissions), [signed calls](https://www.twilio.com/docs/sendgrid/for-developers/tracking-events/getting-started-event-webhook-security-features)
- SendGrid, read for the plugin on 2026-12-23: [sending](https://www.twilio.com/docs/sendgrid/api-reference/mail-send/mail-send), [its errors](https://www.twilio.com/docs/sendgrid/api-reference/mail-send/errors) and [limits](https://www.twilio.com/docs/sendgrid/api-reference/mail-send/limitations), [answers](https://www.twilio.com/docs/sendgrid/api-reference/how-to-use-the-sendgrid-v3-api/responses), [limits on requests](https://www.twilio.com/docs/sendgrid/api-reference/how-to-use-the-sendgrid-v3-api/rate-limits), [events](https://www.twilio.com/docs/sendgrid/for-developers/tracking-events/event), [how events are sent again](https://www.twilio.com/docs/sendgrid/for-developers/tracking-events/twilio-sendgrid-event-webhook-overview), [removing an address](https://www.twilio.com/docs/sendgrid/api-reference/bounces-api/delete-a-bounce)
