# 0003: Accounts and site names

- **Status:** Approved by the founder on 2026-12-21, including the details of the later changes (Decisions 24, 39–47 and 49–53) and the rule for lost accounts (Decision 46). The safety period of 7 days (Decision 44) was decided on 2026-12-22. One rule is **Proposed** and still needs the founder's answer: which login must stay (Decision 17). On 2026-12-22 the founder decided that no lawyer has to review the terms and the privacy policy, and they are published. Two points marked **Lawyer** are not in them, and are still open.
- **Date:** 2026-12-21
- **Scope:** Creating an account on componentor.com and reserving the name of a future hosted site. Payment and site creation come later.

**How to read it:**
- **Decided** means the founder already decided it. References like *0001/D34* point to decision 34 in [0001](0001-foundation.md).
- **Approved** means it was a recommendation and the founder has approved it.
- **Proposed** means a recommendation that still needs approval, with its reason and the alternatives.
- **Verified** claims were checked: about Laravel for Rust in the vendored 0.4.0 code, about Apple and GitHub in their own documentation. **Unverified** ones are marked.
- **Numbers are stable.** Decisions 34–53 were added later and sit in the section they belong to, out of order.
- **Founder** and **Lawyer** mark what we can't settle ourselves.

**In short:** you sign in with Google, GitHub or Apple and choose a name such as `bakery`. It's yours until 90 days after hosting opens. You can add passkeys and a second step to protect the account. There is no limit on names, but hoarding them isn't allowed. Nothing is charged, and no site exists yet.

---

## Decided by the founder

1. **People can register for a hosted site** on componentor.com. Every new site gets its own name (slug) and its own subdomain.
2. **Customer sites live on their own domain, componentor.app,** never on componentor.com. A site named `bakery` gets `bakery.componentor.app`. *Why:* customers' sites run other people's code. A separate domain keeps that code away from our visitors' logins, and one bad site can't ruin componentor.com's reputation. The founder bought the domain on 2026-12-21, for three years.
3. **Accounts and name reservation come next,** before payment and automatic site creation.
4. **Accounts are created with Google, GitHub or Apple** (0001/D32, revised). There are no passwords.
5. **Hosting is paid only,** with no free tier and no trial (0001/D35).
6. **An account is personal or an organization** (0001/D34).
7. **Tokens are quantum-ready and short-lived** (0001/D51 and D52).
34. **Sign in with Apple** is offered next to Google and GitHub. *Why:* the iOS app will need it. Apple requires an app with Google or GitHub sign-in to also offer one that lets people hide their email address (App Store rule 4.8, verified). Apple's own is the simplest way to meet that.
35. **One account, several ways to sign in.** A signed-in person can connect Google, GitHub, Apple and passkeys. They all open the same account.
36. **Biometrics and two-factor sign-in are supported.** Biometrics means passkeys: Face ID, Touch ID, Windows Hello or a security key.
37. **No limit on names per account.** Unused names are released after 90 days (Decision 24).
38. **Google Analytics loads only after the visitor agrees** (Decision 47).
48. **Names are for sites people plan to build.** Hoarding names, or holding them for resale, is not allowed.
    - The system finds accounts that may be breaking this rule and lists them for an administrator. It never blocks, bans or releases anything because of it.
    - Only an administrator bans an account or releases hoarded names, always by hand.
    - The owner gets a warning and 14 days to explain before names are released.

---

## Where it lives

8. **The control plane becomes a real app, with its own database (Approved).** Accounts and names go into `componentor-control-plane`, a second Laravel for Rust app. *Why:* 0001/D33 and 0002/D16 already separate this from the CMS. Every self-hoster runs `componentor-server`, and none of them should get our customer accounts.
   - *Alternative:* build it inside `componentor-server` first. It's quicker by a few days, but means moving live accounts later.
9. **The control plane serves componentor.com (Approved).** The landing page, the download page and the analytics tag move there from `componentor-server`.
   - *Why:* otherwise anyone who self-hosts `componentor-server` would publish our landing page with our analytics tag.
   - **Afterwards:** `componentor-server` shows a neutral start page until it can show a site's own content. It names the project but doesn't use the logo, so the logo has one source: `partials/mark.html` in the control plane. Since 2026-12-27 that source is `crates/design/resources/views/mark.html`, which the website and the CMS share.
   - **The switch:** the new app is deployed next to the old one, checked, and then takes over the address. Going back is a routing change.
   - **Later:** the marketplace is the commerce plugin running on a CMS (0001/D44). How that shares componentor.com with the control plane is decided in that piece.
   - *Alternative:* a separate address for accounts. It adds a second origin to secure and gains nothing now.
10. **The library is named `componentor_control_plane`, not `app` (Approved).**
    - **Problem (verified):** Laravel expects the name `app`. Two libraries with that name in one workspace build today, but Cargo warns that they overwrite each other's output and that this may become an error.
    - **Fix (verified):** Laravel supports other names if the app registers its own crate for discovery. A test checks that settings, commands and event listeners are all found.
    - *Alternative:* a separate workspace, which would duplicate the build and the lock file.
11. **Two kinds of user, never mixed (Approved):**

    | | componentor.com account | User of a site |
    |---|---|---|
    | Stored in | the control plane's database | that site's own database (0002) |
    | Used for | names, billing, marketplace | writing, editing and running one site |
    | Roles | owner, admin, member, billing | administrator, editor, author and so on |

    When hosting opens, a site can accept a componentor.com sign-in through `user_identities.provider = componentor`, as 0002/D16 plans. This record doesn't build that.

---

## Data

12. **Tables (Approved).** IDs are UUIDv7, as in 0002. Text compares byte for byte on every database.

    | Table | Holds |
    |---|---|
    | `people` | name, contact email, time of last sign-in, which sessions still count, since when the account has a passkey or second step, when it will be deleted, when its owner was told that nobody uses it |
    | `accepted_terms` | person, version of the terms, when it was accepted |
    | `identities` | person, provider (Google, GitHub or Apple), the provider's permanent user ID, email, whether the provider verified it. Provider + user ID is unique. |
    | `passkeys` | person, public key, a name such as "My phone", added, last used |
    | `second_steps` | person, encrypted authenticator-app secret, last code used |
    | `recovery_codes` | person, keyed hash of each code, when it was used |
    | `pending_sign_ins` | hash of `state`, what Apple sent back (encrypted), expiry after 10 minutes |
    | `apple_notices` | hash of the ID of each notice from Apple, whose login it was about, what happened and when. Kept for 8 days, so that none counts twice. |
    | `staff` | person, who added them and when, when removed |
    | `name_reviews`, `name_review_signs` | account, why it's listed with the figures, status, who decided, reason |
    | `name_cases`, `name_case_names` | warnings and decisions: account, names concerned, reason, when the 14 days started, the owner's reply, outcome, appeal |
    | `name_complaints` | the name, who complained and why, status, who decided |
    | `bans` | person, reason, who and when, appeal, when lifted |
    | `blocked_logins` | keyed hash of a banned person's provider and user ID, expiry |
    | `accounts` | kind (personal or organization), display name, whether members must use two-factor sign-in |
    | `memberships` | account, person, role |
    | `invitations` | account, role, hash of the invitation token, expiry, who used it |
    | `reserving_stops` | an organization that staff stopped from reserving names, why, appeal, when lifted (added in step 9) |
    | `owner_searches` | an organization whose owners are all blocked: who on the staff asked the members and when, which group is asked and until when, when it will be deleted (added in step 9) |
    | `owner_refusals` | a member who was asked and said no (added in step 9) |
    | `ownership_offers` | an admin whom the version before `owner_searches` asked. Nothing reads or fills it any more, and the next release removes it (step 9) |
    | `site_names` | the name (unique), account, status, times |
    | `sessions` | hash of the session token, person, encrypted content, start, last use, browser type |
    | `notices`, `closed_notices` | notices to everyone, and who has closed which (0007) |
    | `emails` | emails that wait, and for 7 days which address got one, without the text (0007) |
    | `former_addresses` | an address that left an account, and until when it still hears what happens there (0007) |
    | `unreachable_addresses`, `email_reports` | addresses that our emails don't reach, and hashes of the reports about that (0007) |
    | `deleted_accounts` | ID and day of accounts that were deleted (0007) |
    | `audit_log` | who did what, when and to what |

    - **Sign-ins are matched by the provider's user ID, never by email.** Emails change hands; those IDs don't.
    - **Not stored:** profile pictures, provider tokens, or the raw profile.
    - *Alternative:* one `users` table with a provider column. It can't hold several logins for one person.
13. **Roles (Approved):**

    | Can | Owner | Admin | Member | Billing |
    |---|---|---|---|---|
    | See the account's names | yes | yes | yes | yes |
    | Reserve or release a name | yes | yes | no | no |
    | Invite and remove people | yes | yes, except owners | no | no |
    | Change roles, delete the organization | yes | no | no | no |
    | Manage payment (later) | yes | no | no | yes |

    - Everyone gets a personal account when they sign up, with themselves as its only member.
    - An organization always has at least one owner.
    - None of these roles gives any power outside the account. Componentor's own staff are separate (Decision 49).
    - Laravel's policies enforce the table, and every action checks them on the server.
    - *Alternative:* custom roles. Nobody needs them yet.
14. **Invitations are links (Approved).** An owner or admin copies a link and sends it themselves. It works once, expires after 7 days, and can be cancelled. The invited person sees the organization and role before accepting. *Why:* we can offer organizations without running an email service. *Alternative:* emailed invitations, once we send email anyway.
15. **Audit log (Approved).** It records sign-ins, connected logins, passkeys and second steps, recovery codes used, roles, invitations, names reserved or released, and everything staff do, with the reason. The app only adds entries; only the retention job in Decision 29 removes them. No tokens and no full session IDs are logged.

---

## Sign-in

16. **Use Laravel's social login for Google and GitHub, and add a nonce (Approved).** Apple is in Decision 39.

    | Protection | Google | GitHub |
    |---|---|---|
    | `state`: the reply belongs to this browser | built in (verified), single use | same |
    | PKCE: a stolen code is useless | built in, S256 (verified) | sent by Laravel (verified), and GitHub supports it (verified) |
    | `nonce`: the ID token belongs to this sign-in | **we add it** and compare it on return | not possible: GitHub sign-in has no ID token |
    | ID token check | recipient and issuer (verified). We add expiry and nonce. | the public profile and the email addresses are fetched from GitHub's API |

    - **A correction to 0001/D51 (verified):** Laravel does not check the signature on Google's ID token. It relies on having fetched the token directly from Google over TLS. The OpenID Connect standard allows that for this flow, and we keep it. If a token ever arrives any other way, its signature must be checked.
    - **Permissions asked for:** only name and email. At GitHub that is `user:email` alone, which gives the public profile and the email addresses. We discard the provider's token right after sign-in.
    - *Alternative:* our own OAuth code. More to get wrong, for no gain.
17. **Logins are never linked automatically (Approved).** To use several, sign in with one and connect the others in the account settings.
    - **If the email already belongs to an account,** a new sign-in stops with "You already have an account. Sign in with Google, then connect GitHub."
    - **Only a verified email counts** for that message and as the contact address. Without one, sign-in explains how to verify it at the provider.
    - **Connecting or removing a login** needs a fresh check (Decision 44). The last Google, GitHub or Apple login can't be removed, even with passkeys, so a lost device never means a lost account.
    - **The oldest login stays until another one has been connected for 7 days (Proposed, built, not yet seen by the founder).** *Why:* the safety period in Decision 44 needs a login from before the thief came. Without this rule, a thief could connect a login of their own, disconnect the owner's, and only then add a passkey.
        - The page says why, and from which day and time it's possible.
        - Whoever proves themselves with a passkey or second step whose safety period is over doesn't have to wait.
        - *The price:* someone with only one login, which was stolen, can't throw it out for 7 days after connecting another. Until then they must take it back at Google, GitHub or Apple.
        - *Alternative:* no waiting, but a login that was disconnected can still undo changes for 7 days. That also protects an account with two old logins (see build step 6), but then a stolen login that its owner disconnects keeps that power for 7 days as well.
    - *Why logins are never linked automatically:* "verified" means the provider checked the address at some point, not that the same person controls it today.
    - *Alternative:* link by verified email, as Laravel's guide suggests. Smoother, but whoever takes over an old address takes over the account.
18. **Our own session after sign-in (Approved).** The browser holds one random token, and the database holds only its hash.

    | Rule | Value |
    |---|---|
    | Ends when unused for | 24 hours |
    | Ends no matter what after | 14 days (0001/D52) |
    | New token | at sign-in, after the second step, at a fresh check, and when a sign-in method is added or removed, always only in the browser that does it. Not when a role changes: see below |
    | Every other browser signed out | when a login is disconnected, and when two-factor sign-in is turned on (decided by the founder on 2026-12-22). When somebody becomes staff, every browser is (Decision 49) |
    | Sensitive actions | need a fresh check (Decision 44) |
    | "Remember me" | not offered. Laravel's version lasts 400 days (verified), which 0001/D52 forbids. |

    - **No new token for what happens elsewhere (changed on 2026-12-25, and approved by the founder the same day).** This decision first gave every browser of a person a new token when a role changed or a sign-in method was added or removed. It came with the next request, whichever that was.
      - *What went wrong:* a new token makes the old one worthless at once. That next request is often one that the page makes on its own, and a browser drops its answer when the person goes to another page. Two requests at once, such as from two tabs, had the same problem. Then the browser held only the old token, and the person was signed out.
      - *What the new token was for:* that nobody gets new rights with a token from before. But rights aren't kept in the session. They are read from the database at every request, so a new role counts at once, and a lost one is lost at once. It didn't stop a thief either: whoever asked first, the owner or the thief, got the new token.
      - *What still protects:* sign-in and every proof of who someone is give a new token, in the answer to the person's own step. Taking a login away and turning on two-factor sign-in still sign out every other browser, and so does "sign out everywhere".
      - *Alternative:* let the old token work until the browser has used the new one. Then nothing gets lost, but every session can have two tokens, also one that a thief has.
    - **Known small nuisance (written down on 2026-12-28, from reading the code):** if an answer was finished before somebody signs in, but reaches the browser after the answer to the sign-in, it can put the old cookie back. That token is dead, so the person has to sign in once more. Nobody else is signed in, and nothing is done in anyone's name. The CMS uses the same sessions, so it holds there too. Nothing is built for it now.
    - **Sign out everywhere** deletes all of a person's sessions at once. The settings page lists active sessions by browser type and last use.
19. **Close the gaps in Laravel's sessions (Approved).**

    | Gap (all verified) | Fix |
    |---|---|
    | The database stores the session ID itself, so a leaked database gives working logins | Our own session store, through Laravel's extension point, saves only a SHA-256 hash |
    | Session content is unencrypted by default | Turn encryption on, with AES-256-GCM |
    | No absolute time limit | The sign-in time is kept in the session and checked on every request. It survives token changes, so the 14 days can't be extended. |
    | IDs are 40 letters and digits, about 238 bits | Small patch: 43 characters, just over 256 bits |
    | The cookie-name prefix uses HMAC-SHA-1 | Small patch: HMAC-SHA-256 |
    | "Log out other devices" is tied to passwords | Our own sign out everywhere |

    **This needs a rule change:** patches to our Laravel copy may today only affect browser builds. The two security patches change native builds too. I propose a second, separate list for security patches: each tiny, tested, and offered upstream. *Alternative:* a session system of our own, which is far more code to secure than two small patches.
20. **Cookies and forged requests (Approved):**
    - **Session cookie:** `__Host-` prefix, `Secure`, `HttpOnly`, `SameSite=Lax`, no domain. The browser then sends it only to componentor.com itself, over HTTPS, and never to scripts.
    - **Local development** uses the same cookie without the prefix, because `localhost` has no HTTPS.
    - **Forged requests:** every change is a POST that must come from our own pages. Laravel's strict origin check does this (verified) and avoids its extra script-readable cookie. Very old browsers can't sign in. The only exceptions are the two addresses Apple posts to (Decisions 39 and 40).
    - **Return addresses** after sign-in are limited to our own paths.
    - **Page rules:** account pages load no outside scripts, can't be shown inside other sites, and are never cached. The public pages keep working without cookies of ours.
    - **Real visitor addresses:** the app must trust only our own proxy, or every visitor would share one rate limit.

39. **Our own Apple sign-in (Approved).** Laravel has no Apple support, and its login code can't receive Apple's reply (verified).

    **The problem:** when we ask for a name or email, Apple sends the browser back with a form POST from Apple's own site. Our session cookie is `SameSite=Lax`, so the browser leaves it out, and we can't tell who came back.

    **The solution** keeps the cookie exactly as strict:
    1. We save a hash of `state` in the database and the `state` itself in the session.
    2. Apple posts to `/auth/apple/callback`. That address signs nobody in. It only accepts a `state` we are waiting for, stores Apple's reply encrypted, and redirects to a normal page.
    3. The browser does send the cookie to that page. The page finds the reply through the `state` in the session, uses it once, and finishes the sign-in.

    A test in Chrome and Firefox confirmed that the cookie is missing in step 2 and present in step 3. Safari must be tested before launch. *Alternative:* a separate `SameSite=None` cookie. It works, but it's one more cookie that other sites can cause to be sent.

    | Topic | What we do |
    |---|---|
    | Client secret | Apple wants a signed ES256 token, not a fixed password, and allows up to six months (verified). We sign a new one for each use, valid for 5 minutes. |
    | Private key | the real long-lived secret. It stays in the encrypted deployment settings and is replaced once a year. |
    | ID token | we take it only from Apple's token address over TLS, and check issuer, recipient, expiry and nonce. A copy that came through the browser is ignored. |
    | PKCE | not mentioned in the Apple documentation we read. The nonce, the client secret and Apple's 5-minute single-use codes protect the exchange. |
    | Who it is | Apple's permanent user ID, never the email |
    | Name | Apple sends it only the first time, through the browser (verified). We treat it as text typed by the person, and they can change it. |
    | "Email verified" | reported to arrive sometimes as text instead of true/false (unverified). We accept both. |

    - **Hidden email addresses:** people can give us a relay address that Apple forwards. It only works for senders we've registered with Apple (verified), so that must be done before we email anyone at such an address.
    - **Local testing:** Apple refuses `localhost` and IP addresses (verified). Daily work uses a faked Apple. A real test needs HTTPS on a real domain name.
    - **The iOS app** should use the same Apple team, with our web ID grouped with the app's ID, so a person is the same user in both. **Unverified** until the app exists.
40. **Leaving Apple cleanly (Approved).**
    - **Deleting the account or removing the Apple login** also cancels the permission at Apple, which Apple expects (verified). That takes a fresh Apple token, so the person confirms with Apple once more. We use that token immediately and throw it away.
    - **If they can't confirm,** we still delete the account and link to Apple's page for removing access. Apple accepts that (verified).
    - **Apple also notifies us** when someone withdraws permission, stops email forwarding or deletes their Apple account. These messages arrive directly, not in answer to our own request, so we check their signature.
      - *Permission withdrawn:* sessions started with Apple end.
      - *Forwarding stopped:* the address is marked as unusable.
      - *Apple account deleted:* the Apple login is removed. If nothing else can open the account, it's deleted after 30 days.
    - *Alternative:* store Apple's refresh token, as Apple suggests. Then we'd hold a long-lived secret for every Apple user, just for the day they leave.
41. **Avoiding and repairing double accounts (Approved).** The risk is highest with Apple, where a hidden email address hides that the person already has an account.
    - **Before creating anything,** an unknown login gets the question "Are you new here?" with two choices: **Create an account**, or **I already have one**. The second lets them sign in the usual way, and then connects the new login.
    - **If a login already belongs to another account,** connecting it stops and explains why.
    - **A login that moves here from an empty account counts as new** from that moment, for the safety period (Decision 44) and for Decision 17.
    - **An empty account can be removed in one step:** "This login opens another account, which is empty. Delete that one and connect the login here?" It's safe because the person has just proved they control both.
    - **Empty means** no names, no organizations, no other login, no passkey, no second step, no open warning or ban, and not waiting to be deleted (Decision 30). That is checked again in the same transaction.
    - **If both hold something, nothing is merged.** The person signs in to each and decides what to release or hand over.
    - *Alternative:* merging full accounts. Combining roles, owners and later payments is where such code goes wrong.

### Passkeys and two-factor sign-in

42. **Authenticators are not tokens (Approved).** 0001/D52 says no credential may last more than 30 days. A passkey that expired every month would be useless. So we separate the two:

    | | Token | Authenticator |
    |---|---|---|
    | What it is | gives access to whoever holds it | proves who a person is |
    | Examples | session, invitation, API token | passkey, authenticator app, recovery code |
    | Lifetime | at most 30 days, always | until the person removes it |
    | What it gives | access | only a normal session, with the limits in Decision 18 |

    **Rules for authenticators:** the owner sees each one with the dates it was added and last used, and can remove it at once. Adding one needs a fresh check. Every attempt is rate-limited. A leaked database must not be enough to use one.
43. **Three kinds, all optional (Approved).** No customer is forced to use them, except where an organization requires it (Decision 45). Staff must (Decision 49).

    | | Used for | What we store |
    |---|---|---|
    | **Passkey** | signing in, or as the second step | only a public key. Fingerprints and faces never leave the device. |
    | **Authenticator app** (6-digit codes) | the second step | the secret, encrypted with AES-256-GCM. Each code works once. |
    | **Recovery codes** | the second step when the others are lost, and the fresh check for everyone with a passkey | 10 codes, each stored as a keyed hash and usable once |

    - **Signing in with a passkey counts as both steps,** because it needs the device and the person's face, fingerprint or PIN. We refuse passkeys that skip that check.
    - **Turning on two-factor sign-in** requires saving the recovery codes first. After that, every Google, GitHub or Apple sign-in asks for the second step.
    - **No codes by SMS.** They can be stolen by taking over the phone number.
    - **Libraries (checked 2026-12-21):**

      | Library | For | License | Status |
      |---|---|---|---|
      | **`webauthn-rs`** 0.6.3 (recommended) | passkeys | MPL-2.0 | released this month, widely used, no OpenSSL. Its authors say SUSE's security team has audited it. |
      | `passkey-auth` 0.3.2 | passkeys | MIT or Apache-2.0 | active, but young and little used |
      | `webauthn_rp` 0.3.0 | passkeys | MIT or Apache-2.0 | no release since April 2025 |
      | **`totp-rs`** 6.0.0 (recommended) | authenticator apps | MIT | released in August 2026, widely used |

      MPL-2.0 works with our MIT license. Only changes to the library's own files must be published under MPL.
    - **Checked when building:** signing in without typing a username does need a part of `webauthn-rs` that its authors mark as a preview. Build step 6 says what we chose.
    - **Known limits:** passkeys use signatures that a future quantum computer could break, and we can't change that (0001/D51). Authenticator apps commonly support only SHA-1 codes. That's acceptable here because a code lives for 30 seconds and attempts are limited.
44. **When we ask again (Approved).** A **fresh check** means proving who you are within the last 10 minutes: with a passkey, the second step or a recovery code if the account has a passkey or a second step, otherwise by signing in again. It's needed to:
    - add or remove a login, passkey, authenticator app or recovery codes, or turn two-factor sign-in off
    - release a name, or delete an account or organization
    - change owners, or change an organization's two-factor rule
    - download my data
    - do anything as staff that affects someone else

    **The safety period (decided by the founder on 2026-12-22).** Someone who steals a login could add a passkey first, and the owner could then never pass a fresh check again. So for 7 days after the first passkey or two-factor setup, a fresh sign-in with a login that was already connected is enough to undo it, and to sign everyone else out.
    - **It starts** when an account without a passkey and second step gets its first one, and lasts exactly 7 days. More passkeys, an app or two-factor sign-in don't extend it. When the last one goes, it's over, and the next one starts a new period.
    - **Undoing takes away** all passkeys, the app, two-factor sign-in and the recovery codes at once. The logins stay, so the page then asks the owner to disconnect the ones that aren't theirs, and to change their password at the provider.
    - **The owner sees it** on their account page for as long as it lasts, and at the second step and the fresh check, where they would get stuck. Every address of the account also gets an email when it starts (0007, built).
    - **The accepted downside:** a thief who has the login can also undo the owner's new protection in those 7 days.
    - People who had a passkey or second step before this was built have no safety period.
45. **Organizations can require two-factor sign-in (Approved).** An owner who uses it can turn the rule on. Members without it stay members, but can't open the organization until they've set it up. Invitations say so before anyone accepts. *Why:* one careless member can otherwise expose everybody's sites. *Alternative:* removing those members, which loses their roles.
46. **No back door for lost access (Approved).**
    - **Lost phone:** use another passkey or a recovery code.
    - **Lost Google, GitHub or Apple login:** use another connected login or a passkey. The account page recommends having at least two.
    - **Lost everything:** we can't open the account, and staff have no tool that can. *Why:* whoever can talk support into removing a second step can take over any account.
    - **Every change to a sign-in method** is shown at the person's next visit, and also emailed (0007, built). The first passkey or second step is the most urgent one, because only 7 days are left to undo it (Decision 44).

---

## Site names

21. **What a name may look like (Approved):**
    - 3 to 40 characters: `a`–`z`, `0`–`9` and single hyphens, with at least one letter
    - no hyphen first or last, and no double hyphens. That also rules out `xn--` names, which browsers show as foreign letters.
    - capitals are lowered and spaces around the name removed. Anything else gets an explanation and a suggestion, such as `kafé` → `kafe`. We never change a name silently.
    - *Alternative:* international letters. They allow lookalike names such as a Cyrillic "а", and customers can connect their own domain later instead.
22. **Reserved and lookalike names (Approved):**
    - **Technical and official words are blocked:** `www`, `api`, `admin`, `mail`, `login`, `support`, `billing`, `status`, `security`, `componentor` and more. The list is in the repository, with tests.
    - **Lookalikes of those are blocked too,** such as `adm1n` or `c0mponentor`.
    - **Offensive words and well-known brands** go on a short separate list. A person can review a refusal.
    - **Between customers,** only the exact name counts. `my-shop` and `myshop` may belong to different people.
23. **Exactly one winner (Approved).** The database's unique rule decides, not a check beforehand. If two people press "Reserve" together, one gets the name and the other sees "just taken" with suggestions. It works the same on PostgreSQL, MySQL, MariaDB and SQLite, and tests race them on each.
24. **No limit, but unused names are released (decided by the founder; details Approved).**
    - **No cap** on names per account or organizations per person.
    - **Unused** means no paid site uses the name.
    - **The 90 days start when hosting opens,** or when the name is reserved if that is later. *Why this reading:* counted from the reservation alone, names would expire before anyone could use them.
    - **We warn by email 30 days and 7 days before.** Automatic email must therefore work before hosting opens.
    - **No renewing by re-reserving:** a name released this way is free for others at once, but the same account can't reserve it again for 30 days.
    - **Dropped:** the earlier rule that released names after 12 months without a sign-in. The 90 days do that job.

    **Two kinds of release, easily confused:**

    | | Unused name | Hoarded name |
    |---|---|---|
    | Why | no paid site after 90 days | breaks the rule in Decision 48 |
    | Who releases it | the system, automatically | an administrator, by hand |
    | Applies to | everyone, including people who did nothing wrong | one account, after a review |
    | Warning | 30 and 7 days before | 14 days to explain |
    | Possible from | 90 days after hosting opens | the day reservations open |
25. **Release and renaming (Approved):**
    - **A name that never had a site** is free again after 7 days, and its last owner can take it back during that time. Taking it back doesn't restart the 90 days.
    - **A name that has had a site** will be held for 12 months, so nobody can take over old links. That starts to matter when hosting opens.
    - **Renaming** is releasing one name and reserving another. Moving names between accounts waits until there's a need.
26. **Squatting and bots (Approved, revised for no limit):**
    - Signing in is required to check or reserve names, so names can't be harvested anonymously.
    - The rate limits in Decision 31 slow bots down. They aren't a limit on how many names someone may own.
    - **What this doesn't stop:** at 10 names an hour, one patient person can still collect about 240 a day, and more with several accounts. They keep them until an administrator acts or the 90 days end.
    - The rule, the review list and the administrators in Decisions 48–53 deal with those.
    - No CAPTCHA and no tracking service. If bots get through, we add a self-hosted check.
27. **Complaints about names (Approved):** the terms let us refuse, freeze or reassign a name for impersonation, trademark infringement or abuse. A complaint goes to a contact address, a person decides, and the decision is logged. The wording is in the published terms.

### Hoarding: found automatically, decided by a person

49. **Administrators are called Componentor staff (Approved).** *Why:* "owner" and "admin" are already roles inside a customer's organization, and "administrator" is a role inside a site.
    - **Staff is not a role in any account.** It's a separate list. A person on it also has an ordinary account, with no extra rights there.
    - **Appointing the first one:** the person creates an ordinary account and turns on two-factor sign-in. Someone with access to the server then runs a command, `staff:add`, with that account's ID. Later ones are added and removed the same way.
    - **Becoming staff signs the person out everywhere (built on 2026-12-25).** *Why:* whoever is in the account already, on a forgotten computer or with a stolen session, must not be there when it can do more. The command can't tell which browser is the person's own, so they sign in again, with the passkey or second step that the staff pages need anyway.
    - **No web page can make anyone staff,** and there is no default account, setup page or secret in the repository. *Alternative:* a list of email addresses in the settings. Emails change hands, so it's weaker.
    - **Protection:** staff pages need a passkey or second step at every sign-in. A ban or release also needs a fresh check and a written reason. To everyone else the pages answer "not found".
    - **What staff can't do:** sign in as someone else, remove a second step, or act on their own account.
    - **Everything is logged,** including opening a person's details.
50. **The review list (Approved starting values).** A daily job looks for these signs, using only data we already keep:

    | Sign | Listed when |
    |---|---|
    | Many names | more than 20 in one account, or in all accounts the same person owns |
    | Fast collecting | more than 10 names within 24 hours |
    | Accounts that look connected | 3 or more accounts created from one IP address within 7 days, with more than 20 names together |
    | Taking names back | the same names released and reserved again 3 times |
    | A complaint | added by staff by hand |

    - **The list shows why:** each sign with its figures, the names, and earlier decisions about the account.
    - **A sign is not proof.** Offices, schools and mobile networks share IP addresses, so that sign must never be the only reason for a ban or release. IP addresses are kept for 30 days, so older connections can't be seen.
    - **"Reviewed and fine"** takes an account off the list, with a reason such as "agency with real customers". It comes back only if its names have doubled since, a new kind of sign appears, or someone complains.
    - **Nothing happens by itself.** Being listed changes nothing for the account, and the person isn't told until staff decide to act.
    - *Alternative:* a combined risk score. It's harder to explain to the person and to check.
51. **The warning and the 14 days (Approved details).** This piece sends no automatic email, so a warning goes two ways:
    1. **A notice in the account,** shown on every page after sign-in. It names the rule, the names concerned, the reason and the last day to answer, with a box for explaining.
    2. **An email written by hand** by staff, sent from our contact address.

    - **The 14 days start** when the email has been sent and the notice is up. If the email bounces or can't be sent, they start when the person first sees the notice.
    - **An honest gap:** someone with no working address who never signs in again can't be warned, so their names aren't released for hoarding. They go through the automatic release after the 90 days instead. Apple relay addresses are in this group until our sender address is registered with Apple.
    - **During the 14 days,** the account can't reserve more names. Everything else works.
    - **Afterwards,** staff read the answer and decide name by name. No answer doesn't release anything by itself.
    - **Released names** become free for others after 7 days, so a mistake can be corrected. The old owner can't take them back alone.
52. **What a ban does (Approved).** A ban applies to a person. An organization isn't banned, but staff can stop it from reserving names.

    | | During a ban |
    |---|---|
    | Sessions | all end at once |
    | Signing in | opens only one page: the reason, the appeal, download my data and delete my account |
    | New names, organizations and invitations | not possible |
    | Existing names | stay reserved and unchanged. Releasing them is a separate decision with its own 14 days. |
    | Organizations | other members carry on. The banned person loses access. If they were the only owner, staff can make an existing admin the owner, if that person agrees. Since 2026-12-23 also another member, and what happens if nobody agrees is in step 9. |
    | A paid site (later) | a ban alone doesn't switch it off. That is decided under the hosting terms. **Lawyer.** |
    | Their data | the right to download and delete it stays |
    | Coming back | if a banned person deletes the account, the same Google, GitHub or Apple logins are refused for 12 months. We keep only a keyed hash of them. |

    - **Someone with a new login can come back.** We can't prevent that. The new account appears on the review list only if it shows a sign.
    - **When to ban:** for repeated or serious abuse. For hoarding, releasing the names after a warning is normally enough. A ban without warning is for clear harm, such as impersonation or attacks.
    - **Undoing a ban** takes one action with a reason. Access returns at once, and so do names still held. Names that someone else has reserved since can't come back.
    - **Appeals** are written on the ban page or sent to the contact address, and answered within 14 days. Another staff member decides if there is one. While there is only one, the same person must look again, and we say so.
53. **Terms, in plain words (Approved draft). The [published terms](../legal/terms.md) are what counts:**

    > Reserve names for sites you plan to build. There is no limit. Don't collect names to keep others from using them, and don't sell or rent out reservations. We look for signs of this automatically, but a person always decides. If we think you're breaking the rule, we tell you why and give you 14 days to explain before we release any name. For serious or repeated abuse, we can close your access. You can appeal, and you can always download or delete your data.

---

## What people see

28. **The flow (Approved):**
    1. **Reserve your site name:** a button on the landing page. It replaces nothing: Download stays where it is.
    2. **Sign in:** "Continue with Google", "Continue with GitHub", "Continue with Apple" or "Use a passkey", with links to the terms and the privacy policy. A new login is asked "Are you new here?" (Decision 41).
    3. **Choose a name:** the page says whether it's free as you type, and shows the rule: "Names are for sites you plan to build."
    4. **Reserved:** the name, who holds it, and what happens next.
    5. **Your account:** names, organizations and members, connected logins, passkeys and two-factor sign-in, active sessions, download my data, delete my account.

    **Wording on the page where you choose, and again on the confirmation:**

    > **This reserves a name. It isn't hosting yet.** Your site can't be opened until hosting is ready. Hosting will be a paid service. You pay nothing now, we don't ask for a card, and you're not committing to buy anything.

    - The confirmation says when the reservation expires.
    - No price and no opening date appear until both are decided.
    - Every page works without JavaScript, on phones and with a keyboard. The live check is an extra on top. Passkeys are the exception: browsers only offer them through JavaScript.
    - The Apple button follows Apple's own design rules.
    - The design follows the design language in 0001, with server-rendered HTML and our own SVG icons.

### The account pages are a dashboard (2026-12-27)

The founder asked for `/account` to look more like a dashboard, like the CMS. How it does that is our decision. The founder hasn't seen it yet.

- **The same frame as in the CMS (0006):** the menu at the left with the logo, the trail and the page's main button at the top, and the person with "Sign out" at the bottom of the menu. On a phone, the menu opens from a button.
- **One look, in one place.** The colors, the parts and the frame moved out of the CMS into `crates/design`, and both apps take them from there. *Why:* a copy would soon differ. Each app keeps only what the other doesn't need. The website's public pages are as before.
- **Five short pages instead of one long one:** Overview, Site names, Organizations, Sign-in and security, and Your details. Staff have two more, in a group of their own that nobody else sees. A hosted site is still on the page of its name.
- **The Overview says what you have, and what needs you:** names, organizations, a deletion that is under way, an address that our emails don't reach, a warning or a decision about names, an invitation, an organization that needs an owner or two-factor sign-in, few recovery codes, and what changed about signing in during the last 7 days. If you have only one way in, it suggests a passkey. If you have nothing yet, it has one next step. It has no charts, and no numbers that aren't about you.
- **What was about the whole account is still on every page:** the deletion with its button, unread notices, and warnings with their answer.
- **After a change in how you sign in, you are back at Sign-in and security.** After leaving or deleting an organization, you are at Organizations. Before, both led to `/account`.
- **What takes something away comes last,** on the page it belongs to, with a plain button.
- **Pages with one thing to do have no menu:** signing in, the second step, an invitation for somebody who isn't signed in, a blocked account, and the terms and the policy.
- **Every address from before still works,** also those in emails that were sent. What a person may do, the fresh checks, the safety period, the limits and the legal texts are the same.
- **Buttons are as high as in the CMS:** at least 44 pixels on phones and touch screens, and lower with a mouse. Before, they were 44 everywhere.
- **Known limit, the same as in the CMS:** without JavaScript, in a browser that doesn't know `command` buttons, the menu on a phone doesn't open. The trail and the links on the pages still work.

---

## Privacy

This is a plan for building it, not legal advice.

29. **Keep little, and not for long (Approved; the rows on sign-in methods, reviews and bans are Approved):**

    | Data | Why | Kept |
    |---|---|---|
    | Name, email, provider and its user ID | sign-in and contact | until the account is deleted |
    | Passkeys (public keys), authenticator-app secret, recovery-code hashes | protecting the account | until removed or the account is deleted |
    | Reserved names | the service itself | until released |
    | Sessions | staying signed in | at most 14 days |
    | Audit log | security and disputes | 12 months |
    | IP address | rate limits, abuse, and finding connected accounts | 30 days, in the audit log only |
    | Reviews and warnings | keeping names fair, and disputes | 12 months after the decision |
    | Bans and their reasons | the same | as long as the ban lasts, and 12 months after |
    | Keyed hash of a banned person's logins | stopping a return | 12 months after the account is deleted |

    - **Automatic detection is a form of profiling (Approved).** The privacy policy must say that we look for hoarding, which data we use, that a person always decides, and how to object. The decision must be real, so the list shows the figures and never suggests an outcome.
    - **Download my data** includes reviews that led to a warning or a ban. **Lawyer:** whether it must also include reviews that ended with "fine".

30. **Your data is yours (Approved):**
    - **Download my data** gives one JSON file straight away.
    - **Delete my account** takes effect at once for someone who confirms with a passkey or second step that no login can undo any more, and after 7 days for everyone else (changed by the founder on 2026-12-22). *Why:* someone with a stolen login passes the same check as its owner. During the 7 days the account works as before, every page says when it will be deleted, and whoever is signed in can keep it.
    - **What deleting means:** signed out everywhere, names released, sign-in methods and personal data deleted, except the ban data in Decision 29. For Apple logins, see Decision 40. Log entries stay without the name and email until they expire. Backups follow their own schedule, which the policy must state.
    - An organization's only owner must first hand it over or delete it.
    - **Email use:** only messages about the account and reservation, including that hosting has opened. Marketing would need a separate, optional yes. No emails are sent in this step.

47. **Analytics only after a yes (decided by the founder; details Approved).**
    - Nothing is loaded from or sent to Google before the visitor agrees.
    - "No" is as easy to choose as "Yes", and looks just as important.
    - The choice is remembered for 12 months, only in that browser, and can be changed from the footer at any time. After that we ask again. An answer from before we kept the time counts as no answer.
    - The question says who asks, that the cookies last up to 2 years, and where the answer can be changed.
    - The footer shows the company's name, organization number and contact email. The postal address is in the terms and the privacy policy (decided by the founder).
    - Analytics never runs on sign-in or account pages, whatever the choice.
    - **Our ID at Google is a setting,** `GOOGLE_ANALYTICS_ID`, and isn't in the source code (since 2026-12-24). Without it there is no Google Analytics, no question and no "Cookie settings", and the pages may not contact Google at all. *Why:* the source code becomes public, and whoever runs it must not report to us.

**Needed before anyone can sign in:**
- **Privacy policy and terms of service.** We draft them from what's actually built. The founder read and approved them on 2026-12-22, and decided that no lawyer has to review them. They are valid from that date. What they still mark as missing must be built or taken out first.
- **What we first wanted to ask a lawyer about,** before the founder decided that it isn't needed: the legal basis for each kind of data, minimum age, consumer rights for a free reservation, how long an unused account may be kept, the hoarding rule and appeals, agreements with our suppliers, and transfers of data outside the EEA.

---

## Security and testing

31. **Rate limits (Approved starting points; rows marked * were added later and approved too),** counted in the database so they survive restarts and apply across copies of the app:

    | Action | Limit |
    |---|---|
    | Start or finish a sign-in | 20 per 10 minutes per IP address |
    | Try a second step or recovery code * | 5 per 10 minutes per person |
    | Wrong codes from an authenticator app † | 30 per 24 hours per person |
    | Try a passkey * | 20 per 10 minutes per IP address |
    | Check a name | 30 per minute per person |
    | Reserve or release | 10 per hour per person |
    | Create an organization or invitation | 10 per day per person |
    | Open an invitation link ‡ | 20 per hour per IP address |
    | Download my data | 5 per day per person |
    | Changing the name, and choosing the contact address | 10 per day per person, for each of the two |
    | Logins and passkeys on one account | 20 of each |

    † Added in a review of build step 6, which explains it. Approved by the founder on 2026-12-22.

    ‡ On a site of its own, only wrong codes count, for every kind of link, and a right one always works (changed after a security review on 2026-12-25). *Why:* behind a proxy that isn't trusted, a stranger and the owner seem to come from one address, so 20 wrong codes would keep the owner out. It's safe because a code has 256 random bits, and can't be guessed with any number of tries.

32. **Security review before launch (Approved).** It must at least try to:
    - sign in as someone else: forged or reused `state`, wrong nonce, swapped code, unverified email, connecting someone else's login
    - abuse Apple's return address: a forged or repeated POST, another person's reply, a forged notification
    - skip the second step, reuse a code, guess recovery codes, or add a passkey without a fresh check
    - lock an owner out in the safety period, or undo protection after it or with a newer login
    - use the "empty account" step to take over or delete an account that isn't empty
    - become staff, reach staff pages, or ban and release without a fresh check or a reason
    - get someone else listed or banned on purpose, for example by sharing their network or sending false complaints
    - get around a ban: an old session, a second login, or an organization
    - run script on the staff pages through a name, an explanation or an appeal
    - keep or steal a session: an old token after sign-in, use after sign-out or after 14 days, tokens in logs, a copied database
    - reach another account's data by changing an ID, or raise one's own role
    - get past the name rules, hold a name beyond its 90 days, or take a name by racing
    - forge a request from another site, be redirected to another site, or run script through a name or profile
    - guess, reuse or outlive an invitation
33. **Tests (Approved):**
    - Every test runs on PostgreSQL, MySQL, MariaDB and SQLite.
    - Google, GitHub and Apple are always faked, and passkeys use a software authenticator. Laravel's simple fake skips `state` and the token exchange (verified), so the security tests fake the providers' HTTP replies instead and run the real sign-in code.
    - Time is moved forward in tests to prove every expiry.
    - A test fails if any token can live longer than 30 days (0001/D52), or if an authenticator can be used as a token.
    - **Hoarding (Approved):** each sign is tested just below and just above its value. Tests prove that the daily job changes nothing but the list, that no name is released before the 14 days or without a person, that a reviewed account stays off the list, and that every line in the ban table holds.

---

## What the founder must supply

| What | Details | Needed for |
|---|---|---|
| **The domain** | **Done:** componentor.app is bought. Keep it on auto-renew. | showing addresses |
| **Google sign-in, live** | Website: `https://componentor.com`. Redirect URL: `https://componentor.com/auth/google/callback` | going live |
| **Google sign-in, local** | A separate client. Redirect URL: `http://localhost:8001/auth/google/callback` | trying it locally |
| **GitHub sign-in, live** | An OAuth app owned by the componentor organization. Callback: `https://componentor.com/auth/github/callback` | going live |
| **GitHub sign-in, local** | A separate OAuth app. Callback: `http://localhost:8001/auth/github/callback` | trying it locally |
| **Apple Developer Program** | a paid membership, preferably in the company's name because the iOS app will use it too | Apple sign-in, iOS app |
| **Apple sign-in** | An App ID, a Services ID and a key, made as in [At developer.apple.com](#at-developerapplecom). They become the settings `APPLE_TEAM_ID`, `APPLE_CLIENT_ID`, `APPLE_KEY_ID` and `APPLE_PRIVATE_KEY`. | Apple sign-in |
| **The day of the new texts** | The day from which the terms and the privacy policy name Apple, as `APPLE_WORDS_FROM`. It must be later than `UPDATE_WORDS_FROM`, and Apple stays off until it has come. | Apple sign-in |
| **Apple, real test** | A second return URL on a test address with HTTPS, such as `https://dev.componentor.com/auth/apple/callback` | testing before launch |
| **Staff** | who reviews the list and answers appeals. Each needs an account with two-factor sign-in. | opening reservations |
| **Legal entity** | company name, registration number, address | policy and terms |
| **Contact address** | a mailbox that is read, and can send, for privacy, abuse, complaints, warnings and appeals | policy, terms and warnings |

- Google also asks for an app name, a logo, and links to the home page, privacy policy and terms before it shows the sign-in to everyone.
- **Client secrets and the Apple key never go in this repository or in chat.** Live ones go into the encrypted deployment settings, and local ones into the ignored `.env` file.
- Building and testing can start without any of this.

### At developer.apple.com

Checked against Apple's documentation on 2026-12-28. It takes the Account Holder or an Admin of the team. The identifiers below are examples: they can be anything that is free, but can't be changed later.

1. **The App ID.** Certificates, Identifiers & Profiles > Identifiers > **+** > App IDs > App. Description "Componentor", Bundle ID `com.componentor.app`. Tick **Sign in with Apple** and press Edit (or Configure) next to it: "Enable as a primary App ID", and under **Server-to-Server Notification Endpoint** `https://componentor.com/auth/apple/notices`. Save, Continue, Register.
2. **The Services ID.** Identifiers > **+** > Services IDs. Description "Componentor", which is what people see at Apple. Identifier `com.componentor.login`: this is `APPLE_CLIENT_ID`. Continue, Register. Open it again, tick **Sign in with Apple**, Configure:
   - Primary App ID: the one from step 1.
   - Domains and Subdomains: `componentor.com`
   - Return URLs: `https://componentor.com/auth/apple/callback`

   Next, Done, Continue, Save. Apple no longer asks for a file on the domain.
3. **The key.** Keys > **+**. Name "Componentor Sign in with Apple", tick **Sign in with Apple**, Configure, choose the App ID, Save, Continue, Register. **Download** the `.p8` file: that works once. The Key ID on that page is `APPLE_KEY_ID`, and the file is `APPLE_PRIVATE_KEY`, for example as base64: `base64 < AuthKey_ABC.p8`. An App ID can have two such keys, so one can be replaced without a pause.
4. **Emails to hidden addresses.** Services > Sign in with Apple for Email Communication > Configure > Email Sources **+**: the domain `componentor.com` and the address `account@componentor.com`. If the email supplier uses a domain of its own for bounces, that one too. Apple shows whether SPF is in order.
5. **The Team ID** is under Membership details: `APPLE_TEAM_ID`.

All five were done on 28 December 2026, and signing in with a real Apple account worked that day.

Then set the five settings and start the app again. If something is missing, the log says which. `/sign-in` shows the button when all of it is there.

---

## Build steps

Each step is tested on all four databases and reviewed before the next.

1. **The app:** the control plane as its own Laravel app with its own database, image and tests. Built. Locally it uses port 8001, so it can run next to the server on 8000.
2. **The site moves:** the landing page and analytics tag move over, and componentor.com switches to the new app.
   - Built: the site is in the control plane, with the same addresses, content and headers. The server has a neutral start page. `componentor dev --control-plane` runs the control plane locally.
   - Done: componentor.com has run on the control plane since 2026-12-22. Before the switch, every page, file and header matched the old version.
3. **Sessions:** hashed tokens, limits, cookies and the two patches.
   - Built: the session store, both time limits, new tokens, the list of sessions, sign out and sign out everywhere, the cookie and page rules, the check of return addresses, the two patches and an hourly clean-up. No page uses a session yet, so visitors see no difference. Tests attack it, and also run two copies of the app on one database.
   - Kept beyond the table in Decision 12: which sign-in method started the session, because Decision 40 needs it, and whether the session must get a new token. Nothing uses that last one any more (Decision 18), and a later release takes the column away.
   - "Browser type" is stored as two words, such as `firefox` and `linux`. The address of the visitor isn't stored.
   - **Changed after a security review on 2026-12-23, not yet seen by the founder:**
     - *A visitor without a session doesn't get one just for a message,* such as "That took too long". Otherwise a stranger could fill the table without any limit. The address of the sign-in page has the message's name instead, and the page says only what is on a fixed list.
     - *A proxy that isn't in `TRUSTED_PROXIES` is said once in the log,* and still not trusted. That took a third small security patch, because Laravel removes the headers before any of our code runs.
   - Not done: the patches haven't been offered upstream. Rate limits come with sign-in, in step 4. The fresh check (Decision 44) is complete since step 6.
4. **Sign-in:** Google and GitHub, personal accounts, connecting logins, double accounts, sign out everywhere.
   - Built: one provider interface with Google and GitHub, the tables this step needs, creating an account, connecting and disconnecting logins, repairing double accounts, "sign in again" as the fresh check, rate limits for signing in, the audit log, and plain pages that work without JavaScript. Tests attack it on all four databases, also with two copies of the app, and run the whole flow in Chromium, Firefox and WebKit.
   - A provider exists only when both its client ID and its secret are set. With none, as on the live site, there are no sign-in pages, and visitors see no difference.
   - The tests use a stand-in for Google and GitHub that isn't part of the app, so no setting can turn it on. `examples/stand_in.rs` in the control plane runs the app with it.
   - Smallest choices, all easy to change:
     - *A waiting login is never connected without a last question.* After "I already have one" and signing in, the person must still say yes, because somebody else may have left that login waiting on a shared computer.
     - *One account per email address,* compared in lower case. The database enforces it.
     - *Changes to logins* are shown on the account page for 30 days, rather than once. An intruder could otherwise see the message first and make it go away. Each kind of change has one line for each provider, with how many times and the last time. So the page stays short, and nobody can bury a new passkey or login under other changes.
     - *The rate limit has its own table,* because Laravel's limiter lets almost twice as many through. A whole home network counts as one address (IPv6 /64). Refused tries don't count. The address is kept only as a keyed hash.
     - *Several logins at the same provider* can be connected. A login at a provider that is turned off doesn't count as a way in.
     - *A fresh check* doesn't extend the 14 days.
     - *Connecting a login asks for the fresh check twice:* before going to the provider, and when they come back. If the 10 minutes ended on the way, the login waits, as after "I already have one". Changed after a security review on 2026-12-23, not yet seen by the founder.
     - *Google and GitHub always ask which login to use,* so "sign in again" takes a click. They may not ask for the password.
     - *The hourly clean-up of the audit log* (Decision 29) already runs. The rest of the clean-up comes in step 11.
   - Not done: a real sign-in at Google or GitHub, because the apps don't exist yet. The links to the terms and the privacy policy (Decision 28) came with step 11, but the texts there are drafts: **sign-in must stay off on the live site until the real ones are approved.** Google's own button design comes with the screens in step 8.
5. **Apple:** sign-in, cancelling the permission, and Apple's notifications.
   - Built: "Continue with Apple" wherever Google and GitHub are, with one account, fresh checks, undoing, blocks, "your data" and deletion as for them. Leaving takes the permission back at Apple, and Apple's notices are heard. Tests attack it on all four databases, also with two copies of the app, and run the whole flow in Chromium, Firefox and WebKit, with and without JavaScript.
   - It's there only with all four settings, a key that can be read, and the day in `APPLE_WORDS_FROM`. Otherwise its addresses answer 404 and no page, text or policy names it. With only some, the log says at the start what is missing.
   - **What Apple's documentation says now** (read on 2026-12-28), where it adds to the decisions or differs:
     - *Cancelling a permission* takes the refresh token or the access token from the same exchange. We use the refresh token. The person still goes to Apple once more, because we keep neither.
     - *The address for notices* belongs to the primary App ID, not to the Services ID, and there is one for the whole group. If an iOS app ever has its own Services, they share it.
     - *A notice* is a POST with JSON, `{"payload": "…"}`, signed by one of Apple's public keys. It has an ID (`jti`) and the time it was made, but **no expiry**. So we take one for 7 days, and remember its ID for 8.
     - *The kinds* are `consent-revoked`, `email-disabled`, `email-enabled` and `account-deleted`. Older texts say `account-delete`, so both count.
     - *Not said:* whether Apple tries again after an error, whether `event_time` is in seconds or milliseconds, and whether `events` is an object or text with one in it. We take both forms of each. We also answer clearly: 200 when we took it, also if we knew it or it's about nobody here, 503 when we couldn't fetch Apple's keys.
     - *Not said either:* whether a notice is addressed to the Services ID or to the App ID. Everything else that Apple signs for a website is for the Services ID, so only that counts. One that is signed by Apple for anybody else is refused, and the log says for whom. **Look there after the first real one.**
     - *A company's or school's Apple account* can have no email address. Then it's like an address that isn't verified: no account.
     - *The domain* no longer needs a file from Apple on it.
   - **How the reply waits.** `pending_sign_ins` gets its row when somebody leaves for Apple. The POST can only fill in a row that exists, is empty and is younger than 10 minutes, and answers the same whatever it got. The page after it reads and deletes the row in the browser that started, and the nonce ties the code to that browser.
   - **Leaving.** The page for disconnecting offers Apple once more, or "only here" with a link to Apple's own page. So does the page for deleting the account. If the account waits for 7 days, the permission is taken back at once: whoever keeps the account is asked again at Apple. If Apple can't be reached, the login is gone here all the same, and the page says where to finish.
   - **Notices.** *Permission withdrawn* ends the sessions that began with Apple before that moment. *Forwarding stopped* marks the address as one that doesn't arrive (0007), and *started* takes that away. The newest one counts, in whatever order they come. *Apple account deleted* removes the login and ends its sessions, unless the login was connected after that.
   - **When nothing opens the account any more,** its addresses hear at once that it will be deleted in 30 days, and that they can answer. A login with the same address is told the same, and until when. After 30 days it goes, unless a passkey or another login opens it after all, others would miss it as the owner of their organization, or a site of it is used. Those wait for a person.
   - Smallest choices, all easy to change:
     - *Apple's keys* are kept for an hour in each copy of the app. A key we don't know is looked up again at most once a minute, or anyone could make us ask Apple all the time.
     - *Without a name and with a hidden address* the account is called "You", because the first part of such an address means nothing.
     - *The button* says "Continue with Apple" everywhere, also where others say "Connect", because Apple allows only its own words. It's black in light and white in dark.
     - *The terms and the policy* name Apple from a day of their own, and the ones before stay readable.
   - **No 30 days' notice for this (decided 2026-12-28).** The policy promises one for changes that mean something to people. Apple is one more choice, and touches only those who choose it, who can read about it first. So the texts with their dates are enough, and `APPLE_WORDS_FROM` can be any day after `UPDATE_WORDS_FROM`.
   - What is left open: a session that is saved in the very moment in which "permission withdrawn" is handled can outlive it. It's the person themselves, who has just signed in at Apple, and it ends like every other session.
   - Not done: a real sign-in, a real notice and an email to a real hidden address. They need the account at Apple. So step 12 has them.
6. **Passkeys and two-factor sign-in:** passkeys, authenticator apps, recovery codes and fresh checks. Built before step 5, because it can be tested in full without an outside account.
   - Built: signing in with a passkey without typing who you are, passkeys and an authenticator app as the second step, 10 recovery codes, the fresh check as in Decision 44, and all of it on the account page with dates and a list of changes. Until the second step is passed nobody is signed in, and a test tries every address there is. Tests attack it on all four databases, also with two copies of the app, and run the whole flow in Chromium with a pretend device. The pages are tested in Chromium, Firefox and WebKit.
   - As in step 4, none of it exists without a sign-in provider, and visitors of the live site see no difference.
   - Passkeys need JavaScript, because browsers offer them only to scripts. `account.js` is our own small file and does nothing else. Everything else works without JavaScript, and the pages say so where a passkey can't be used.
   - **The preview part of `webauthn-rs`.** It's meant for suggesting passkeys while someone types. We use only its check, which is the same code as for other passkeys, and always ask the device to check the person. The other ways were worse: asking for an email address first would show strangers who has an account, and the library's own low-level interface comes with stronger warnings. Because it may change, the version is locked, and our tests don't use the library to make the answers it checks.
   - **When a passkey's counter goes back** we refuse it. Some devices count each use, so a count that isn't higher than the last one can mean that the passkey was copied. The passkey isn't removed, or someone with a copy could lock the owner out. The owner sees it on the account page and in the log. Passkeys in phones and password managers don't count, and always say 0, so this never concerns them.
   - Smallest choices, all easy to change:
     - *A passkey is no substitute for the last login* (Decision 17). It does count as a way in when a passkey is removed, and an account with one isn't empty (Decision 41).
     - *A passkey never creates an account.*
     - *From the first passkey on,* a login is no longer enough for a fresh check, also with two-factor sign-in off. That's Decision 44 to the letter. The safety period is the only exception.
     - *Recovery codes come with the first passkey,* and with two-factor sign-in. They count once they are saved, which means that one of them was typed back. That doesn't use it up. Whoever says "Not now" sees on the account page that they have none, and so does everyone who added a passkey before this was built. Getting codes needs a fresh check.
     - *What a recovery code proves.* With two-factor sign-in on, it's the second step. With it off, it only passes the fresh check, and never opens an account without a login. Getting codes never turns two-factor sign-in on: that has a page of its own.
     - *Turning two-factor sign-in on* gives new codes and ends the old ones, because those were saved for less. *Turning it off* deletes the app. Passkeys stay, and so do the codes of someone who has a passkey. While it's on, the last app or passkey can't be removed.
     - *When the last passkey goes* and two-factor sign-in is off, the codes go too. A login is then enough again, and old codes must not come back to life with the next passkey.
     - *With three or fewer codes left* we warn on the account page, and after each code that is used, with a link to new ones.
     - *App codes* of the half-minute before and after count too, because clocks differ, but never one from before the last code that was used.
     - *The 5 tries per person* are counted separately for signing in and for the fresh check. So someone who got into a login can use up the first, but can't keep the owner from throwing them out. Codes also have a limit of 20 per 10 minutes per address, and so has asking for a passkey. Passkeys have no limit per person.
     - *Slow guessing of app codes.* With only 5 tries per 10 minutes, someone who keeps a stolen login could guess for ever: 720 codes a day, which succeeds with a chance of about 6% in a month and 55% in a year. So there may also be only 30 wrong app codes in 24 hours. That makes it about 0.3% in a month and 3% in a year, and the owner sees it long before.
     - *When those 30 are used up,* only codes from the app are paused. They aren't checked, not even right ones. Recovery codes can't be guessed and passkeys can't either, so both still work, and the page says so. Signing in and the fresh check are counted separately here too.
     - *What counts.* A right app code doesn't count towards the 30. It's counted first and taken back only once it has proved right, so tries at the same moment never get more than 30 guesses. A try that one limit refuses doesn't count for any other. The tries are kept for 24 hours instead of 10 minutes, still without addresses: only as keyed hashes.
     - *What the owner sees.* A second step or fresh check that fails goes into the audit log, never with what was typed, and at most 10 times in 24 hours for each kind and login. The account page shows them in one line for each kind and login, above the changes, with the number of days and the last time that was logged. It says that someone got past that login and what to do about it. The owner's own typing mistakes show up as well, so it says "if it wasn't you".
     - *What this doesn't solve.* Someone with a stolen login can keep using up the 5 tries per 10 minutes, and so hold up every code at sign-in for as long as they go on. A passkey still works then, and so does a browser that is already signed in. An owner with neither has to take the login back at Google, GitHub or Apple first. In the safety period these limits don't matter: undoing needs no code.
     - *A sign-in waits 10 minutes* for its second step, and a passkey question 5 minutes.
     - *Disconnecting a login and turning on two-factor sign-in sign out every other browser.* The one that did it stays signed in with a new token. Any other change only gives the browser that makes it a new token, and leaves the others as they are (Decision 18).
     - *How that holds at the same moment.* Each person has a number that goes up together with the change, and a session or a waiting second step with an older number is over. So a sign-in that was being checked when the change came opens nothing, even if its session is saved a moment later. A change from a browser that has just been signed out is refused too. If two browsers do this to each other, one wins, and only its change happens.
     - *Someone halfway through a sign-in* must begin again, also when another login was disconnected than the one they used.
     - *Undoing in the safety period* has a page of its own, `/sign-in/undo`, which lists what will go. It works without JavaScript, and before the second step. The login must have been proved in the last 10 minutes and connected before the period began. The same second doesn't count as before. A passkey isn't enough there, because that's what a thief has. The browser that does it is signed in with a new token, and its login doesn't become any fresher by it.
     - *A sign-in with a passkey that is undone at the same moment* opens nothing. This was a gap: such a sign-in read which sessions still count after it had checked the passkey, and now it reads both together.
     - *How the oldest login is protected* (Decision 17, proposed). The check happens under the same lock as the removal, so no order or moment gets around it. An old login whose provider is turned off doesn't count.
     - *What neither rule solves.* All of it gives the owner 7 days, counted from the first thing the thief does:
         - A thief who only connects a login and waits 7 days can then disconnect the owner's and add a passkey on the same day. The account page shows the new login all that time, but nothing more.
         - With two old logins of which one is stolen, the thief can disconnect the other one at once. The owner must then take the stolen one back at the provider within 7 days.
         - After undoing, a login that the thief connected still opens the account until the owner disconnects it. If the owner protects the account again before that, the thief's login counts as an earlier one and can undo it.
         - An account that holds nothing but a passkey counts as empty again once that is undone. A thief with its login could then have it deleted by connecting the login to an account of their own (Decision 41). Nothing but the account itself is lost, and one with a name in it is never empty.
     - *A passkey works only at the domain in `APP_URL`.* If the control plane ever moves to another domain, everyone must add new ones.
   - Not done: a try with real phones and security keys, and with a real authenticator app. Safari and Firefox run the pages, but their passkey window can't be tested automatically. The organization rule (Decision 45) is in step 9.
7. **Names:** rules, reserved words, reserving and releasing.
   - Built: the rules and lists, reserving, releasing and taking back, the pages for that, the names on the account page, and the check while someone types. Everything but that check works without JavaScript. It's tested on all four databases, also with two copies of the app, and in Chromium, Firefox and WebKit. As in step 4, none of it exists without a sign-in provider. The choices below aren't in the decisions, and **the founder has not seen them yet**.
   - **Which names are refused for what they mean.** The lists are three text files in `src/site_names/rules`: official words, brands and offensive words.
     - *Never because a word is inside another one.* `badminton`, `scunthorpe` and `support-group` are fine. We tried the rules on a dictionary of 234,000 words. Beyond the words on the lists themselves, they refused one: `appleroot`.
     - *A name made only of words from the lists is refused,* such as `login-support` or `paypallogin`, however it's joined. So is every name with `componentor` in it, also divided as in `compo-nentor-oslo`. Only `component-or-` stays allowed, because those are two ordinary words.
     - *Brands and offensive words* are also refused as one word among others, such as `my-paypal-login`, and with digits before or after them, such as `paypal24`. Brands are also found when hyphens divide them: `pay-pal-oslo`. That refuses `drop-box-rental` too, and a person can look at it. An offensive word isn't, or `the-pen-is-mightier` would be one. Brands that are ordinary words or names too, such as Apple and Visa, are refused only alone or with words from the lists: `apple-farm` is fine.
     - *Lookalikes* are digits for letters (`adm1n`), `rn` for `m` and `vv` for `w`. A letter that looks like another one doesn't count, or `mall` would be `mail`.
     - *What this doesn't stop:* `googlemaps-oslo`, or a brand that isn't on the list. Complaints (Decision 27) are for those.
     - *When a person says yes to a refused name,* somebody has to change the list. There is no way yet to allow it for one account.
     - *Names that somebody has already* stay when a list changes.
   - **Suggestions** are up to three names that are free and allowed. A name that is refused for what it means gets none, because a variation is no better.
   - **The table** has one row for each name, with the time it was reserved and the time it was released. Its status is read from those times, so the two can't disagree. A released name counts as free after exactly 7 days, whether or not the hourly clean-up has been there. Only an appeal that waits keeps it longer (step 10).
   - **A fresh check** (Decision 44) is needed to release a name, but not to reserve one or take one back. Taking back gives nothing away, and an owner whose login was stolen may have nothing more than the thief. A release is shown on the account page for 30 days, with the other things to look at.
   - **The 90 days** start with one constant, the date when hosting opens. It's empty, so nothing runs out, and the pages say that there's no date. Filling it in only makes the pages show the day. The automatic release, its warnings and the 30 days before the same account can reserve the name again are not built: they need email.
   - **Deleting the account** releases its names like any others, so they are free for others after 7 days. The row no longer says whose they were, so nobody can take them back, not even with a new account.
   - **An account isn't empty** (Decision 41) while it has a name, or can still take one back.
   - **Limits** (Decision 31): taking back counts together with reserving and releasing. Only what succeeds counts among the 10 per hour. A try that fails counts as a check, and when the 30 checks are used up, as one of the 10. So typing fast never keeps anyone from reserving, and nobody can check more names by pressing the button.
   - **The log** has reserving, releasing and taking back, with the ID of the reservation and never the name. The same ID is used when a name is taken back, so the review list can count that. A name that is reserved again after the 7 days has a new ID, and the log doesn't connect the two.
   - **Accounts, not people, have names,** and the roles in Decision 13 are checked behind the same lock as the change. The page asks which account a name is for (step 9).
   - **Someone else's name** answers "not found", like one that doesn't exist. Whoever wants it is told only that it's taken.
   - **The account page** shows the 10 newest names, and a page of its own has all of them. Staff see the 100 newest and how many there are.
   - Not done: the button on the landing page (step 12).
8. **Screens:** the flow in Decision 28.
9. **Organizations:** members, roles, invitation links and the two-factor rule.
   - Built: creating, renaming and deleting an organization, members with the roles in Decision 13, invitation links (Decision 14), the two-factor rule (Decision 45), choosing which account a site name is for, and what staff can do (Decision 52). Everything works without JavaScript, and is tested on all four databases, also with two copies of the app, and in Chromium, Firefox and WebKit. The founder approved how organizations work on 2026-12-23. The main choices below were shown then, not each detail.
   - **Who does what,** where the table in Decision 13 is silent:
     - *Only owners* change the name, set the two-factor rule, and answer for the organization as a whole. An admin can cancel invitations, except those for owners.
     - *Every member* sees the site names, and who the members are with their roles. Only owners and admins see email addresses, who lacks two-factor sign-in, and the invitations, because only they need them.
     - *A fresh check* (Decision 44) is needed for everything that changes who the owners are: making someone an owner, also with a link, and an owner who leaves, is removed or gets another role. The two-factor rule and deleting need it too. Changing other roles, and inviting others, don't. Whether someone is an owner is looked up behind the lock, so nobody can become one between the question and the change.
   - **There is always an owner who can act.** An owner who is blocked doesn't count when another one leaves or gets another role. *Why:* otherwise the organization would be stuck the moment after. The check happens behind a lock, so two owners who leave at the same moment can't both go.
   - **Somebody else's organization** answers "not found", like one that doesn't exist, and so does a personal account.
   - **An invitation link** has 43 random characters after the `#`, which browsers don't send to any server. The page sends them on in a form and takes them out of the address. Without JavaScript, people paste the link. We keep only a hash and show the link once.
     - *It works for whoever has it,* because we can't know who should have it. So the page with the link says to send it to one person, and the list shows who used it until its 7 days are over.
     - *It works only while whoever made it could still make it.* A removal or a lower role ends it for good. A block, or missing two-factor sign-in where that is needed, ends it for as long as that lasts. *Why:* somebody who is thrown out must not have a way back in.
     - *Used, cancelled, too old and made up* get the same answer, so guessing teaches nothing.
     - *Before accepting,* the page shows the organization, the role, the two-factor rule, and which account the person is signed in to. It doesn't say who made the link. What is accepted is what the page showed, also if another window has opened another link since.
     - *It waits while someone signs in,* gets an account, or connects a new login on the way. Then they are back at the invitation.
     - *It never changes a role.* A member who opens it is told so, and the link still works for someone else.
     - *Creating organizations and links* share the limit of 10 a day (Decision 31 has them in one row).
   - **The two-factor rule** counts two-factor sign-in only. A passkey alone isn't enough, because the account can then still be opened with a login. An owner must have it to turn the rule on or off. A member without it can only read that it's needed, and leave. The organization's names, warnings and data are closed to them everywhere, also in the download. This also holds for an owner who turns it off later.
   - **Site names:** whoever can reserve for an organization is asked who the name is for. A name can't move to another account later (Decision 25).
   - **Deleting an organization** happens at once after a fresh check. There are no 7 days as for an account (Decision 30). *Why:* Decision 44 asks only for the fresh check, and other owners could otherwise undo each other's decisions for a week. The page says what goes. Names are released, can't be taken back, and are free after 7 days.
   - **Deleting an account** needs somebody else as an owner first, as Decision 30 says. The other ways to lose an account follow 0007 (Decision 12): an unused account, and one that a backup brought back, stay while they are the only owner of an organization *with other members*. An organization with nobody else in it goes with them.
   - **A blocked person** loses their organizations while the block lasts. A warning about an organization's names can still be read and answered by them only if no other owner or admin can.
       Two-factor sign-in isn't asked of them for that, because nobody can turn it on during a block. A member who lacks it where it's needed doesn't count as somebody else who can.
     - *A blocked owner can delete the account* if nobody else is in the organization, which goes too, or if another owner stays behind, even a blocked one (changed after a review on 2026-12-23). *Why:* the organization is as stuck without the one as with both. The last of them takes it along if nobody else is in it.
     - *The only owner of an organization that has other members* must wait until it has another owner or is gone. See "When every owner is blocked" below.
   - **Another owner (Decision 52):** staff see the organizations whose owners are all blocked, and can have the members asked who wants to be the owner. Saying yes needs a fresh check. The page doesn't say why nobody can act. The blocked person stays an owner, and the new one can change that. *Why:* a block can be lifted, and then what was theirs should still be there. How it goes is in "When every owner is blocked" below.
   - **Stopping an organization from reserving names** takes a fresh check and a reason, which its owners and admins read. It keeps the names it has. There is one appeal, answered within 14 days by someone else on the staff if there is anyone, with the same code as the other appeals. It is kept for 12 months after it was lifted. If a shared address is the only sign, staff must tick that their reason stands without it.
   - **Staff** find an organization by its ID or through a member. They see nothing of one that they belong to.
   - **Connected accounts** (Decision 50): the names of organizations count for each person who owns them. An organization that several of them own counts once. *Why:* otherwise, giving the names to an organization would hide them. The sign is put on the personal accounts, as before.
   - **The audit log** also says that an organization went along with its last member. It has two entries when something concerns both an organization and a person or an invitation, because an entry has room for one target.
   - **The download** says which organizations someone belongs to and their role. Everyone gets the invitations that they made or used, without who else did, and whether an organization of theirs needs an owner: when we began to ask, whether they are asked or said no, and when it will be deleted. Owners and admins also get the stops, and the warnings with the reviews that led to them.
     - *That someone else was blocked* isn't in it. A review that led to a block is only in the file of the person who was blocked.
     - *Of an organization that someone can't open,* the file has its name, the role, those invitations, and whether it needs an owner. It has the warnings only if the person is blocked and nobody else can answer.
   - Not done: emails about organizations, which 0007 (Decision 9) doesn't have, except the two that are proposed below. Without them nobody hears, before they open their account page, that they were removed or got another role, that a new member came in, that two-factor sign-in is needed, that an owner deleted the organization, or that staff stopped it. The terms and the privacy policy say how organizations work, and the founder approved the wording on 2026-12-23.
   - **When every owner is blocked (Approved on 2026-12-23, built on 2026-12-23, and tightened the same day after a security review):** staff ask the admins first, then the other members. If nobody accepts, the members get 30 days' notice. Then the organization is deleted, so that the blocked person can delete their account. The founder approved the words in the terms and the privacy policy the same day, and has not seen the details below yet.
     - *Asked in two groups:* staff begin once, with a fresh check. All admins are asked at the same moment, and have 14 days. When each has said no or the time is up, the hourly clean-up asks everyone else, whatever their role, for 14 days too. Without admins, it begins with the others. The first one who says yes is the owner, and all of it is over. *Why:* asking one at a time could take many months, and the blocked owner can't delete the account before that. Now it takes at most 14 + 14 + 30 days, besides the time that staff take to start the 30 days.
     - *Only those who belonged to it when the asking began* are asked, are waited for, and can say yes, also during the 30 days. Someone who leaves and comes back is new. *Why:* otherwise, someone with a leaked link could join on day 29, become the owner and remove everyone, or new members could make it last forever. The start of each membership tells who was there, so there is no list of them. A new membership never gets a time before the asking, even if the clocks of two servers differ.
     - *Who else can't:* someone who is blocked, because they can't act. And a member of staff who began the asking, blocked an owner, or rejected an owner's appeal. *Why:* nobody should be able to block an owner and take the organization over. Someone on the staff who belongs to the organization can't begin, start or stop anything here. Nobody waits for any of these.
     - *Someone without the two-factor sign-in* that the organization needs is asked, because they can turn it on.
     - *What we remember* is who on the staff asked, when, which group is asked, the two days, and who said no. The refusals are deleted when the 30 days start, because everyone can say yes again then. The rest is deleted in the same moment as an owner can act again, and when the organization is gone.
     - *Starting the 30 days* takes staff, a fresh check, and that the second group has had its turn. Staff can stop at any time. Then all of it is forgotten, and a new start begins with the admins again.
     - *Nobody new can join during the 30 days.* No links can be made, and those that exist say that nobody can join the organization at the moment, without its name or a reason. They work again if it stays.
     - *An appeal comes first.* While an owner's appeal against the block waits for an answer, the 30 days can't start, and an organization whose day has come isn't deleted. After a no, the members have at least 7 more days, and the pages show the new day. While it waits, they say "not before" that day. A yes ends all of it. An appeal that comes by email instead of through the page isn't known to the app. So staff must tick that they looked for one before they begin to ask, and again before they start the 30 days. If one comes later, they stop the search by hand.
     - *It stops by itself* when an owner can act again, in the same database transaction. So a lifted block that comes back later doesn't bring the old day back. It also stops when only owners are left, because then nobody is held back (within the hour, if the last member left by deleting the account).
     - *The deletion* is in the hourly clean-up of organizations, behind the same lock as every other change. It is the same as when an owner deletes it: the names are released, and are free after 7 days. The log names the member of staff who began the asking, without an IP address.
     - *When the app was away for more than 30 minutes,* or a backup was restored, everyone gets 30 new days, as for unused accounts (0007). The 14 days go on. Days on which only an older version of the app ran, which doesn't know of the 30 days, don't count either.
     - *Where people see it:* those who are asked, on the account page and on the organization's page. Every member sees the day there, also those who can't open it, and those who can't become the owner read that. Those who are blocked see it on the page about the block, and an only owner also on the page for deleting the account.
     - *Two emails* (approved on 2026-12-23, 0007, Decision 9): one to those who are asked, and one to every member who can act when the 30 days start. *Why:* somebody who doesn't sign in for 14 or 30 days wouldn't know.
     - *The table before it,* `ownership_offers`, stays for one release, so that the version before this one can use the database while the new one starts, and also if we go back to it (0001, Decision 82). The app only empties the rows of a deleted person or organization. **A later release must remove the table,** together with `old_offers` in `organizations/ownership.rs`.
     - *What stays possible:* an admin can still remove other members while they are asked, as always. That can't make the admin the owner without a yes in time.

10. **Staff:** the review list, warnings, releases, bans and appeals. Reservations can't open without it.
   - Built: Componentor staff (Decision 49), blocking accounts (Decision 52), appeals, and what is kept about them (Decision 29). Everything works without JavaScript, and is tested on all four databases and in Chromium, Firefox and WebKit. The choices below aren't in the decisions, and **the founder has not seen them yet**.
   - **Appointing staff** happens only on the server: `staff:add ID --by NAME`, `staff:remove ID --by NAME` and `staff:list`. The ID is on the person's own account page. The command answers with the name and address, so a wrong ID shows.
     - *It needs a passkey or second step that is older than the 7 days* of the safety period (Decision 44), or a thief who has just set one up could be appointed. A blocked person can't be added.
     - *Someone who removes all protection and sets it up again* must be added again. Until then they aren't staff.
     - *Only a sign-in that began with a passkey or second step* opens the staff pages. A fresh check later isn't enough. Sessions from before this was built must sign in again.
   - **Everyone else gets "not found"** at every address under `/staff`, with the same status, headers and text as an address that doesn't exist, whatever the method. New staff pages get this by themselves. Only someone who can open the staff pages sees the link to them on the account page. How long an answer takes isn't hidden.
   - **Finding a person** takes the whole email address, of the account or of a login, or the ID. Staff then see the name, addresses, logins, when the account was made and last used, whether it's protected, a deletion that waits, and blocks with their appeals. They don't see IP addresses, sessions or passkeys. The log says that someone searched, but not for what, and which account was opened.
   - **Blocking** needs a fresh check and a reason of up to 2,000 characters, which the person reads. Nobody can block themselves, or anyone who is on the list of staff: that takes `staff:remove` first, so one stolen staff account can't shut out the others.
     - *At once* every session ends, and so does a sign-in that is halfway. A request that was under way either finishes before the block or is refused.
     - *Every address is refused by default.* A short list says what a blocked person may open, and a test walks through every route, so a new one is closed until someone adds it. Besides the page with the reason, the appeal, the download and the deletion, the list has the fresh check these need, undoing in the safety period, keeping an account that waits to be deleted, and signing out.
     - *A deletion that waits* goes on during a block.
     - *Lifting it* takes a fresh check and a reason too. The person reads that on the account page for 30 days. Any member of staff can do it, also the one who blocked.
   - **An appeal** is one text of up to 5,000 characters for each block, at any time while it lasts. Staff see the open ones with the day they must be answered, 14 days later. To let the block stay, it takes someone other than whoever blocked, if there is anyone else who could answer. Otherwise the same person answers, and the person who appealed is told so. Lifting the block answers the appeal.
   - **Coming back:** when a blocked person's account is deleted, each of its logins is kept as a keyed hash for 12 months. The login then opens no account and can't be connected to one. An old `APP_KEY` must stay in `APP_PREVIOUS_KEYS` for those 12 months, or its hashes are forgotten.
     - *What this doesn't stop:* a login from another provider account, and one that was disconnected before the block. Staff have no way to take a login off the list before the 12 months are over.
     - *An account that is blocked, or on the list of staff,* is never empty (Decision 41), so connecting its login elsewhere doesn't delete it.
   - **What is kept:** a block with its appeal while it lasts, and for 12 months after it was lifted or the account was deleted. A removed member of staff stays on record for 12 months. The hourly clean-up deletes them after that. The download has the person's blocks and appeals, and when staff opened the account, but not who.
   - Built: the staff tools for site names, which are the review list (Decision 50), warnings and releases (Decision 51), and complaints (Decisions 22 and 27). They work without JavaScript, and are tested on all four databases, also with two copies of the app, and in Chromium, Firefox and WebKit. The choices below aren't in the decisions, and **the founder has not seen them yet**.
   - **The review list** is filled by a job that runs once a day and after each start. It only writes to the list. The database does the counting, and an account is never on the list twice.
     - *Only names that an account has now* count. A name that somebody released keeps nobody from it.
     - *Names in several accounts of one owner* put the owner's personal account on the list, unless one of the accounts has too many by itself.
     - *Three accounts from one address:* the address must be exactly the same, and the log entry less than 30 days old. The page names the accounts, but never shows the address.
     - *When only the shared address speaks against someone,* staff can't warn, release or block before they have ticked that their reason stands without it. The server refuses it otherwise. No machine can tell whether the reason is good, so the log and the reason show who said so.
     - *Coming back:* the names have doubled since the last review, or there is a kind of sign that no earlier review had. A complaint isn't put on this list. Complaints have a list of their own on the same page.
     - *"Reviewed and fine"* (added in the security review on 2026-12-23) counts only for the names and signs that were on the page. If the job has found another kind of sign in the meantime, the review stays open, and staff must read the page again.
     - *What was found to be fine* (added in the security review on 2026-12-23) is nothing to go by later. If a shared address is the only new sign, the tick above is needed again.
     - *After 12 months* a review is forgotten (Decision 29), so the account can be listed again for the same reason.
     - *A name that was free and is reserved again* has a new ID, and counts from the start. We leave that gap. Closing it would mean keeping the names that people have released, and anyone could have had the name in between. It must be looked at again before hosting opens, because a new reservation then gets 90 new days.
   - **A warning** is about names that staff choose, at most 500. An account has at most one open warning. The owner sees it on every page, and has one answer of up to 5,000 characters.
     - *The 14 days* start when staff say that the email was sent. If they say that it failed, the days start when the owner sees the notice, or stay as they are if the owner has seen it already. Until staff have said one of the two, there is no last day, and the notice says so.
     - *Saying how the email went* (added in the security review on 2026-12-23) takes a fresh check, because it can start the 14 days.
     - *During the 14 days* the account can't reserve. The owner can still release names and take them back. When the days are over and nobody has decided yet, reserving works again, as the decision says.
     - *An answer that comes late* still counts, until someone has decided. If it comes while staff have the page open, the decision is refused, and they must read it first.
     - *Staff can end a warning early* by keeping every name. Releasing one takes the whole 14 days.
   - **The decision** is made name by name, with one reason for all of them, and nothing is chosen beforehand. A name that the owner has released in the meantime can be released by us too. Its 7 days then start again, so that the owner can't take it back.
     - *Undoing a release* takes a fresh check and a reason, for one name or all, until the name is free.
     - *An appeal* works like the one against a block, with the same code: one text, 14 days for the answer, and someone else on the staff to say no. Undoing everything says yes to it.
     - *A released name waits for the appeal* (changed in the security review on 2026-12-23). We have 14 days to answer, so 7 days weren't enough. The name is free after 7 days, or when the appeal is answered with no, whichever is later.
         - The appeal must come before the name is free, if only by a second. After that the owner can still appeal, but the page says that the name can't come back.
         - There is one appeal for each decision, so nobody can keep a name for longer by writing again. Deleting the account ends the wait.
         - *If we never answer,* the name waits for as long as that takes. Neither the owner nor anyone else can have it. Nothing happens by itself: the staff page shows the appeal as late until somebody answers.
     - *After the 7 days* the old owner can reserve the name again like anyone else.
   - **Complaints** are written down by staff: the name, who complained and how to reach them, and what they say. Each is closed with one of these:
     - *Nothing.* The owner isn't told.
     - *A warning,* as above. That is the usual way.
     - *Freeze:* the owner keeps the name but can't release it or use it for a site, and nobody else can have it. It lasts until staff undo it, or the account is deleted.
     - *Release at once,* for when waiting would cause harm. The 7 days, undoing and the appeal are as after a warning.
     - *Reassigning isn't built.* Names can't move between accounts yet (Decision 25). Whoever complained can reserve the name when it's free.
     - *The owner reads* that somebody complained, and what staff write. Never who it was, or their words. The download says the same.
   - **Nobody on the staff** sees or decides anything about an account that they belong to. If there is only one member of staff, nobody sees it when that person's own account is listed.
     - *The page about a person* (added in the security review on 2026-12-23) leaves out the names, reviews, warnings and complaints of such an account, and a review doesn't show it among the connected accounts.
   - **What is kept:** reviews, warnings, decisions and complaints for 12 months after the last decision. A decision stays for as long as a name is frozen or an appeal waits. When the account is deleted, all of it goes but the complaints, which no longer say whose name it was. A complaint that nobody closes is kept until somebody does.
   - **The download** has warnings and decisions, and the reviews that led to one or to a block. It says that a review that led to nothing isn't in it.
     - *Of an organization,* only its owners and admins get them (added in the security review on 2026-12-23), because only they can answer. The download of members and billing doesn't have them.
   - **An account isn't empty** (Decision 41) while it has an open warning or an appeal that waits.
   - Not done: emails about blocks, which 0007 leaves out, and closing an account ourselves, which the terms also mention. What staff can do about an organization is in step 9. The terms say the same about appeals since 2026-12-23: at any time, on the page or by email (decided by the founder). They also say that we can reassign a name, which we can't. The privacy policy doesn't mention the list of staff, or anything about reviews, warnings and complaints.
11. **Your data:** download, deletion and automatic clean-up.
   - Built, because sign-in can't be turned on without it: deleting the account, downloading the data, changing the name and the contact address, accepting the terms, and the pages `/terms` and `/privacy`, in English and in Norwegian. Everything works without JavaScript, and is tested on all four databases and in Chromium, Firefox and WebKit.
   - **Deleting** has its own page, which says what goes and what stays. It says before the button whether that happens at once, or on which day. It happens in one transaction, together with the note in the audit log, which keeps only the internal ID. The person's own account goes too. An organization's only owner is told to hand it over first.
     - *The 7 days* start when someone asks, and nothing moves them. An hourly job deletes the account when they are over, so it can take about an hour longer. After keeping the account, a new request starts 7 new days. If a passkey or second step gets old enough in the meantime, the account can be deleted at once.
     - *A first passkey doesn't skip the wait* while it's in its safety period (Decision 44). A thief could add one and delete everything with it.
     - *Asking and keeping* both sign out every other browser, and both are on the account page. Undoing in the safety period keeps the account too, because a thief may have asked. In that period, the second step also says when the account will be deleted.
     - *At the last moment* keeping the account wins or loses completely: both wait for the same lock, and the job looks again behind it. Several copies of the app can run the job.
     - *Someone who has become the only owner* of an organization in the meantime isn't deleted. The request is dropped, and the account page says why.
     - *An account that waits isn't empty* (Decision 41), or connecting its login to another account would delete it at once.
     - *How far a stolen login still gets.*
         - The owner must come by within 7 days. Every address of the account is told by email when someone asks (0007), but only where a supplier of email is set up.
         - After the owner has kept the account, the thief can ask again, for as long as the login is theirs. Each time, both can sign the other out. That only ends when the owner takes the login back at the provider, or uses a passkey or second step.
         - A thief can also keep an account that its owner wants to delete.
         - An account with nothing in it but one login can still be deleted at once by connecting that login to another account (Decision 41).
         - A thief who protects the account first, and whose protection nobody undoes for 7 days, can then delete it at once.
     - *What is left for a while:* the audit log until its 12 months are up, with the IP address for 30 days, the keyed hashes behind the rate limits for up to a day, a sign-in somebody left half-finished for up to a day, tables an upgrade has set aside for up to 90 days, and backups. **A restored backup brings deleted people back,** and the app deletes them again by itself, from a list outside the database (0007, Decision 13). That list has the internal ID and the day, for 13 months.
   - **The download** is one JSON file with the profile, logins, passkeys, second step, sessions, accounts, accepted terms and log. It has no keys, codes, hashes or secrets. A download is noted on the account page.
   - **The name** is free text, up to 200 characters on one line. Changing it needs no fresh check, because it opens nothing. The personal account's name follows. Saving the same name again is no change, so it's neither logged nor counted.
   - **The contact address** is chosen among the verified addresses of the connected logins, after a fresh check. It can't be typed. When the login behind it is disconnected, the oldest of the remaining verified addresses takes over, and the account page says so. An address another account uses is passed over. If none is left, the old one stays. This happens even when the day's 10 changes are used up.
   - **The terms** are accepted by creating an account, and the version and time are stored. The version is the day from which the text applies, and a test fails when the text changes. The account page shows which version was accepted, and that a newer one exists.
   - **The texts** are Markdown files in `docs/legal`, built into the app: `/terms` and `/privacy` in English, `/terms/no` and `/privacy/no` in Norwegian, with links between the languages. Without a sign-in provider they answer 404.
     - They are valid from 23 December 2026. The line at the top that said they were not published yet was taken out when sign-in opened. These are kept in `docs/legal/2026-12-23`. The next ones, which say how installations are counted (0008, Decision 17), show from the day in the setting `COUNTING_WORDS_FROM`, and are kept in `docs/legal/2026-12-25`. The policy that also says how the software asks GitHub for new versions (0012) shows from the day in `UPDATE_WORDS_FROM`. From then on, the versions before can be read on the site too, at addresses with their date.
     - They describe what the app does now, and nothing in them is marked as open any more. A test fails if a mark comes back, or if the two languages don't have the same parts.
     - Both languages have one version. We don't store which language someone read.
   - Not done: asking people to accept a newer version of the terms. Cancelling Apple's permission on deletion came with step 5. Notices, emails, unused accounts and restored backups are in 0007.
12. **Launch check:** the security review, the approved policy and terms, live credentials, the first staff member, a working contact mailbox, and a real Apple sign-in in Safari, Chrome and Firefox. Only then does the button appear on the landing page.

**Not in this piece:** payment and prices, creating sites, customer subdomains and their certificates, customers' own domains, automatic email, sign-in to hosted sites or for MCP, the marketplace, passwords, SMS codes, and sign-in providers beyond Google, GitHub and Apple.

**To do before hosting opens:** automatic email, including registering our sender address with Apple. The 90-day warnings depend on it.

**To do when customer sites open:** apply to have the customer domain added to the Public Suffix List, so browsers treat each customer's site as separate from the others. Its conditions are **unverified**.

---

## Open question

- **Founder:** should the oldest login stay until another one has been connected for 7 days (Decision 17)? It's built as a change of its own, so it can be left out. Without it, a thief can get around the safety period in a minute.

---

## Answered questions

**Answered by the founder on 2026-12-22.** All of it is built. Build step 6 has the details.
- **The first passkey or two-factor setup can be undone for 7 days** by a login that was connected before (Decision 44, built). A thief with the login can do that too, which is accepted.
- **"Sign in again" is enough** when someone has no passkey and no second step, even if Google or GitHub doesn't ask for the password. Everyone else must use what they have (built).
- **GitHub's wider permission is gone** (Decision 16). Laravel always asks for `read:user`, which covers the whole profile, and that was first accepted. We now have our own small GitHub sign-in that asks only for `user:email`, and still get the ID, name and email addresses (built).
- **Disconnecting a login signs out every other browser.** So does turning on two-factor sign-in. Someone who already got in is then out at once (built).
- **People get recovery codes with their first passkey,** also with two-factor sign-in off. Someone who loses their only passkey can then still change how they sign in (built).
- **The last Google, GitHub or Apple login can't be removed,** even with passkeys (Decision 17, built).
- **We warn when three or fewer recovery codes are left** (built).
- **30 wrong codes from an app in 24 hours** is the limit (Decision 31, built).

**Answered by the founder on 2026-12-21:**
- **An account is lost for good when someone loses every way in,** for now, because an account only holds reserved names and we send no automatic email yet. Before hosting takes payment, we add a slow way back for people who still have their Google, GitHub or Apple login but lost the second step: they ask for a reset, we email every known address, and after 7 days without an objection the second step is removed. Staff still can't do it for anyone.
- **Analytics asks first** (Decision 47).
- **Names:** there is no limit on names, with release after 90 days (Decision 24) and a rule against hoarding (Decision 48).
