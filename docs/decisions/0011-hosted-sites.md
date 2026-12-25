# 0011: Hosted sites

- **Status:** Approved by the founder in advance on 2026-12-25, before it was written; the founder hasn't read the details. Each choice below is the one we recommended. What still needs a yes is at the end.
- **Date:** 2026-12-25
- **Scope:** Sites that we run for people who have an account on componentor.com: how one is made, opened, stopped, deleted and brought back, what it costs, and what must be true before anybody pays.

**How to read it:** **Decided** points come from earlier records or from the founder. Everything else is a recommendation with its reason, and an alternative where there is a real one. **Unverified** claims must be tested or looked up before we rely on them.

**In short:** a reserved name becomes a running site with one form, in seconds. Each site is one container with SQLite. A small program with narrow rights makes the sites, so that the control plane, which faces the internet, can't take over the servers. We build it now for a few people that we name, without payment. Selling waits for menus and themes.

---

## Decided earlier

- Hosting is paid only, with no free tier and no trial. Nothing exists only in hosting (0001, Decisions 35 and 53).
- Sites live at `NAME.componentor.app`, never on componentor.com (0001, Decision 63).
- One container for each site to begin with, and a capacity gate (0001, Decisions 36 and 38).
- Card data never touches us: Stripe Checkout and Stripe's customer portal (0001, Decision 54).
- 512 MB is the least memory for a site that takes very large pictures. Servers are upgraded when customers come, and prices must cover what is measured.
- **VAT (decided by the founder on 2026-12-25):** consumers pay the VAT of their own country, and it's in the price. Businesses in the EU and the UK with a VAT number get a reverse charge. So componentor.com must ask which country the buyer is in.

## What a person sees

1. **One form on the page of a reserved name:** the site's title, its language, and the button **Make the site**. The page then shows how it goes, and gets a button **Open the site**. That is three clicks from the account page. With payment there's one more step, at Stripe.
   *How long:* the program starts in half a second (measured). We aim for 10 seconds, and say "less than a minute".
2. **Open the site signs you in,** as its administrator, with the componentor.com account. The first sign-in also sets the site up.
   - **How:** the site sends the browser to componentor.com with a question that only this browser can use the answer to. componentor.com checks that the site is this person's, and sends the browser back with a code. The site exchanges it, server to server, for who the person is.
   - **The code** has 256 random bits, works once, for 60 seconds, for this site and this browser only. componentor.com stores its hash. No token stays anywhere after that, only the site's ordinary session.
   - *Alternative:* a passkey for each site from the start. It's one more thing to do before the first page. People can add one afterwards, and then the site also opens when componentor.com is down, or after moving out.
   - *The price:* whoever took over componentor.com could sign in to hosted sites. **Later:** a switch on the site that turns ours off for those who have a passkey.
3. **Only the one who made a site can open it this way, for now.** Others are invited from the site, as on every site.

## What the first version is

4. **We build it now, and sell it after menus and themes.** *Why wait:*
   - **There are no menus, themes or plugins yet.** We tell people that the test version isn't for real websites (0008, Decision 1). We can't take money for one and say that.
   - **Opening starts a clock.** Reserved names run out 90 days after hosting opens (0003, Decision 24). People would have to pay for something unfinished, or lose their name.
   - *Alternative:* sell now, cheaper and called a test.
5. **Until then, only people on a fixed list can make a site.** The list is a setting with the IDs of accounts, and is empty unless we fill it. These sites cost nothing.
6. **Left for later, in this order:** a domain of one's own, several people of an organization with one site, moving a site in with one click, more than one container, and email from sites.

## How sites live

7. **A separate small program makes the sites. The control plane only wishes.**
   - The control plane keeps a list: this site shall run, be stopped, or be gone. The program, `componentor-hosting`, asks for that list, compares it with what is there, and does what is missing.
   - **It calls the control plane, and nobody can call it.** Both prove each call with a key of 256 bits that is never sent.
   - **A wish has an ID, a name and one of three words.** There is no place in it for an image, a command, a setting or an address. Those are in the program's own settings.
   - **It doesn't trust the control plane.** It has its own most number of sites, which the backups of deleted ones count in, deletes at most 10 in an hour, and never erases a backup before 30 days have gone by its own clock.
   - **The cluster doesn't trust the program either:** its rights reach only one part of the cluster, and rules there refuse anything but our image, without special rights and with limits, and any address but the site's own.
   - *What somebody who took over the control plane could do:* stop sites, make sites up to the limit, sign in to sites, and have sites deleted that can be brought back for 30 days. They couldn't run a program of their own, or reach the servers.
   - *Alternative:* the control plane talks to the cluster itself. One hole in a web page is then a hole in every site.
8. **Sites are kept apart.** Each has its own container, disk space and key, runs without any rights on the server, and can write only in its own space. Sites can't reach each other or our own network, only the open internet. They run on servers with nothing else of ours on them. When plugins come and customers can run code, this needs a new review.
9. **SQLite, in the site's own disk space, instead of PostgreSQL (changes 0001, Decision 37).**

   | | SQLite | PostgreSQL that sites share |
   |---|---|---|
   | Memory for each site (measured) | none of its own | about 5 MB, and 70 MB for the server |
   | Empty database (measured) | 1.6 MB | 9.4 MB |
   | Backup | one file with the pictures, by our own command (0010) | two tools, and two moments in time |
   | Upgrade | makes its own copy first | somebody must see to a copy |
   | If it stops | one site stops | every site stops |
   | Moving out | the same file | needs a conversion |
   | Several containers for one site | no | yes |

   *Why:* it's safer, cheaper and simpler for every site that one container is enough for. Pictures are on the same disk space, for the same reasons.
10. **Idle sites keep running (changes 0001, Decisions 37 and 76).** An idle site takes about 14 MB, so stopping it saves almost nothing, and waking it would add a part that can fail. People can stop their own site.
11. **Upgrades:** all sites follow the newest version, a few at a time, first our own. A site copies its database before each one (0010). One that doesn't answer afterwards stops the rest.
12. **Backup:** every night, whole, encrypted, and to another place than the servers. Kept for 30 days. So up to a day can be lost, and the terms must say so. *Before we sell:* once an hour for the database.
13. **Deleting makes a backup first,** reads it back, and only then deletes the site. For 30 days, **Bring it back** restores it. Then the backup is erased. The name stays with the account, and once it's released, nobody else can have it for 12 months (0003, Decision 25).
14. **Moving out** is the backup file, which every Componentor takes. It must be a button before we sell.
15. **When a payment fails:** Stripe tries again for 14 days and we write three times. Then the site is stopped, and its owner can still download everything. 60 days later it's deleted, as in Decision 13. Whoever cancels keeps the site until what is paid for ends.
16. **When an account is deleted,** its sites are too. Nobody can bring them back, and the backups are gone after 30 days. The page before it and the emails about it say which sites those are. **An account counts as used while a site that the person has a right to runs, and for 24 months after it was stopped** (changes 0007, Decision 12): whoever uses the site every day may never come to componentor.com. The right comes from the person's role in the site's account, so whoever made it and left the organization has none. After that come the usual warnings, which name the site. The words for the policy and the terms are in `docs/drafts/unused-accounts-with-a-site.md`, and are published together with hosting.

## What it costs

17. **Measured** on 2026-12-25 with the image of `deb251b8`, in a container with 512 MB and one processor (ARM):

    | | |
    |---|---|
    | Image | 111 MB, shared by all sites |
    | From stopped to the first page | 0.08 to 0.11 seconds |
    | Idle | 17 MB, or 39 MB with files that Linux can drop |
    | While somebody writes | 14 MB |
    | A photo of 50 million pixels, 18 MB | 2.9 seconds, 174 MB at the highest (record 0009 has kinds that fill all 512 MB) |
    | 1,100 visits a second | 17 MB, all of the processor |
    | 30 idle sites at once | 432 MB less free memory: 14 MB each |
    | Disk, with that photo | 20 MB |

    Kubernetes needs a little more for each. That isn't measured.
18. **100 sites on a server with 24 GB, to begin with.** Memory is enough for about 300: 24 GB, less 4 for the system and 2 for four heavy pictures at once, at 60 MB for each site. The disk is what fills first: 100 sites with 10 GB each are 1 TB. The gate counts both.
19. **One plan to begin with:** one site with 10 GB. What it costs isn't decided, and is on componentor.com when hosting opens.
20. **The control plane talks to Stripe itself** (changes 0001, Decision 54, for now). The commerce plugin comes last in the build order.

## Misuse

21. **What can go wrong today is what people write.** Nobody can add scripts, forms, plugins or email to a site, so mining, sending spam and collecting passwords on a page aren't possible yet. Links to such pages are.
    - **A payment comes first,** which keeps most of it away. Names that look like brands are refused already (0003, Decision 22).
    - **An address for reports on componentor.com,** and a button for staff that stops a site, with a reason, a message to the owner and a way to appeal, as for names.
    - **One bad site can get all of `componentor.app` blocked** by browsers. The [Public Suffix List](https://github.com/publicsuffix/list/wiki/Guidelines) tells them that each name is somebody else's. It needs a domain that is paid for more than two years ahead, and usually refuses services with only thousands of users. So we can't count on it at first.
22. **The terms and the privacy policy say what hosting means** before anybody but us has a site: what we promise, what isn't allowed, how to cancel, and what happens to the content.

## Steps

1. **A site that only people on the list can make,** without payment. *You can:* make one from your account, write in it, stop it, delete it and bring it back. Built on a developer's computer; on real servers it waits for the parts outside this repository.
2. **Nightly backups elsewhere, and upgrades.** *You see:* a site that comes back on another server.
3. **What staff need:** the list of sites, stopping one, reports. *You can:* stop a site.
4. **A domain of one's own, and downloading a site.** *You can:* use your own address.
5. **Payment,** first with Stripe's test cards. *You can:* buy a site, let the payment fail, and see what happens.
6. **Security review,** the terms, and the list from 0008. Then hosting opens, after menus and themes.

## What step 1 is, as built

Built on 2026-12-25, and tried with real sites on a developer's computer. A first version was also tried on a small cluster of its own. What changed after a review was tried without a cluster. It isn't on our servers.

- **Where it is:** the pages and the list in `crates/control-plane/src/hosting`, the program in `crates/hosting-worker`, what the two say to each other in `crates/hosting-wire`, and signing in on the site's side in `crates/server/src/people/from_there.rs`. Any Componentor can be signed in to this way, so nothing exists only in hosting. The settings are in each `.env.example`.
- **It's off by itself.** Without `HOSTING_KEY`, no page of componentor.com says anything about it, and its addresses don't exist. With the key and an empty list, nobody can make a site.
- **A site that somebody was let in to stays theirs** when they're taken off the list. Staff can stop one by freezing its name, as for any name.
- **A site and its name belong together.** A name with a site can't be released. One whose site was deleted can, and then nobody can bring the site back. After it, nobody else gets the name for 12 months.
- **Only the maker's account signs in from here,** also when the name is an organization's. Its owners and administrators can stop, start and delete the site.
- **No email is sent** about any of this yet, and the site doesn't tell componentor.com about itself (0008, Decision 17), because we know it already.
- **A site whose name is free goes too.** That happens when staff took the name a year ago and nobody got it back. Its backup is kept for 30 days.
- **One site never waits for another.** Several are worked on at once: 4 stops, 4 starts, and 2 backups or restores. Stops go first. One that fails is tried again after a minute.
- **The program compares its folder with what is really there.** If the folder is lost, it doesn't take a site for gone, and never gives it a new key. It says so in its log, and somebody puts the folder back from its copy. Until then such a site can only run and be stopped.
- **An empty folder isn't taken for the right one.** Only `componentor-hosting begin`, on a new machine, says that it is. Without that mark the program does nothing and tells componentor.com nothing, so a lost disk can't look like deleted backups.
- **The disk:** a site's pictures can take 5 GB (`HOSTING_PICTURE_MEGABYTES`), and what a backup is checked in has a limit too. The program keeps a little room for its own notes, so a full disk never stops those. **What no setting can do** is hold a site's database to its share. That takes storage with real limits, which most simple kinds of storage on a cluster don't have. We need it before anybody whom we don't know gets a site.
- **A new image is used the next time a site starts.** Upgrading those that run is step 2, and so are backups to another place.
- **The program's own disk space holds each site's key and backup.** It must be copied like the sites themselves.

**Still needs a yes from the founder:** the words of the new terms and the privacy policy, and the price before anybody pays.

## If something else was meant

A free place to try the CMS on componentor.com, as 0001, Decision 14 plans:

- The whole CMS runs in the visitor's browser, as WebAssembly, and costs us nothing for each visitor.
- It isn't there yet: the framework doesn't build for browsers. The guess was two to four weeks for a first proof (0001, Decision 9), unverified.
- Nobody else can see such a site, and AI tools can't connect to it, which is the best part of Componentor.
- *Quicker:* one shared site with us that is emptied each hour (0008, Decision 21). It needs protection against what strangers write.
