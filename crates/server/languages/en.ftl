# The texts of the dashboard, in English. languages/nb.ftl has the same names in the same order.
# Short and plain: say what happens, not how it works.

## Who did it. Shown in a small mark, so at most three letters.
you = You
ai = AI

## The menu
main-menu = Main menu
open-menu = Open the menu
menu-dashboard = Dashboard
menu-posts = Posts
menu-pages = Pages
menu-users = Users
menu-log = Event log
menu-updates = Updates
menu-plugins = Plugins
version-end = Version { $version }
menu-settings = Settings
your-account = Your account
your-profile = Your profile
your-look = Language and colors
your-account-there = Your account and your sites
sign-out = Sign out

## Where an entry stands
status-draft = Draft
status-published = Published
status-changed = Changed

## What you can do
publish = Publish
preview = Preview
edit = Edit
duplicate = Duplicate
cancel = Cancel
close = Close
undo = Undo
redo = Do it again
keep = Keep
undo-all = Undo all
keep-all = Keep all
move-to-trash = Move to trash
delete-page = Delete page
new-page = New page
connect = Connect
try-again = Try again
see-all = See all
actions = Actions
saved = Saved

## Lists
column-title = Title
column-status = Status
column-changed = Last changed
search-pages = Search pages
search-posts = Search posts
filter-status = Show by status
filter-all = All
filter-published = Published
filter-draft = Drafts
filter-changed = Changed
filter-trash = Trash
filter-who = Changed by
filter-anyone = By anyone
filter-you = By you
filter-ai = By AI
any-status = Any status
choose-all = Select all
choose-one = Select { $title }
choose-none = Select none
chosen = { $count } selected
more-about = More for { $title }
front-page = Front page
pagination = Page numbers
page-number = Page { $page }
page-of = Page { $page } of { $last }
previous-page = Previous page
next-page = Next page
loading-pages = Loading pages

## Writing
breadcrumbs = Where you are
page-details = About this page
page-settings = Page
history = History
address = Address
parent-page = Under
parent-none = No page
in-search = Show in search engines
formatting = Formatting
text-style = Text style
style-text = Text
style-heading = Heading
style-small-heading = Small heading
format-bold = Bold
format-italic = Italic
format-link = Link
format-list = List
format-quote = Quote
review-count = { $count ->
    [one] 1 change by AI
   *[other] { $count } changes by AI
}
undone-by-you = Undone by you
did-changed = Changed
did-added = Added
did-deleted = Deleted
did-published = Published
optional = Optional
role-administrator = Administrator
role-editor = Editor
role-author = Author

## The dashboard's own pages
column-name = Name
role = Role
no-role = No role
email = Email address
language = Language
colors = Colors
colors-as-system = As the device
colors-as-light = Light
colors-as-dark = Dark
save = Save
remove = Remove
confirm = Confirm
copy = Copy
copied = Copied
not-now = Not now
never = Never
unknown = Unknown
to-dashboard = To the dashboard
step-of = Step { $step } of { $last }
your-name = Your name
your-name-help = Others on the site see it.
your-email = Your email address
name-error = Write a name of at most 100 letters.
email-error = That isn’t an email address.
link-title = Open your link
link-text = Paste the link here if it didn’t open by itself.
link-code = Link
link-over = That link doesn’t work any more. It has been used, or is too old. Ask for a new one.
continue = Continue
changed-meanwhile = Someone else changed this at the same moment. Please try again.
missing-title = Nothing here
missing-text = This page doesn’t exist, or it’s gone.
refused-title = You can’t do this
refused-text = Your role doesn’t allow it. Ask an administrator of the site.
slow-down-title = Too many tries
slow-down-text = { $minutes ->
    [one] Please wait a minute, and try again.
   *[other] Please wait { $minutes } minutes, and try again.
}

## Setting up
setup-closed-title = This site isn’t ready yet
setup-closed-text = Is it yours? Then you set it up with a link from the server.
setup-closed-more = To get one, run this on the server:
setup-closed-from-there = Is it yours? Sign in with the account at componentor.com that you made it with.
setup-language-title = Welcome
setup-language-text = Which language do you want to use? It also becomes the first language of your site.
setup-site-title = Your site
setup-site-text = You’ll be the site’s first administrator.
setup-title-label = Name of the site
setup-title-error = Write a name of at most 100 letters for the site.
setup-email-help = You sign in with it, or need it if you lose your way in. Nobody sees it on the site.
setup-with-passkey = Create the site with a passkey
setup-finish = Create the site
setup-without = Go on without a password
setup-without-help = Then you need a new link from the server each time you sign in. “componentor-server login” makes one.
setup-back = Choose another language
setup-too-late = This site has already been set up, or the link has expired.
setup-done = Your site is ready.
setup-done-codes = Your site is ready. Save your recovery codes, and you’re done.

## Signing in
sign-in = Sign in
sign-in-text = Your face, your fingerprint or your device’s PIN is enough.
sign-in-with-passkey = Sign in with a passkey
sign-in-with-password = Sign in with a password
sign-in-back = Back to signing in
or = or
sign-in-from-there = Continue with componentor.com
from-there-again = That didn’t work, or it took too long. Please try again.
from-there-stranger = That account can’t sign in to this site. Ask whoever runs the site for an invitation.
sign-in-lost = Lost your passkey, or forgotten your password?
sign-in-code-text = Use one of the recovery codes you saved. Each works once.
sign-in-link-title = Sign in as { $name }
sign-in-link-over = That link has been used, or has expired. Make a new one on the server.
signed-in-with-code = You’re signed in, and that code is used up. Add a new passkey now, and remove the one you’ve lost.
signed-in-with-code-password = You’re signed in, and that code is used up. If you’ve forgotten your password, choose a new one now.
signed-in-with-code-both = You’re signed in, and that code is used up. Now replace the passkey you’ve lost or the password you’ve forgotten.
signed-in-new-password = You’re signed in. If you’ve forgotten your password, choose a new one now.
no-codes-title = No recovery codes either?
no-codes-text = Whoever runs the server can make a sign-in link:
recovery-code = Recovery code
code-wrong = That didn’t match. Check it, and try again.
confirm-title = Is it still you?
confirm-text = This change matters, so we check first.
confirm-with-passkey = Confirm with a passkey
confirm-with-password = Confirm with your password
confirm-with-code = Use a recovery code instead
confirm-from-there = Confirm with componentor.com
confirm-by-link = You have no passkey or password. Make a new sign-in link on the server, and open it:

## Passkeys and recovery codes
passkey = Passkey
passkeys = Passkeys
passkey-about = A passkey is your face, your fingerprint or your device’s PIN. It can’t be guessed, or typed on the wrong page.
passkey-not-chosen = Nothing was chosen, or it took too long. Please try again.
passkey-already-there = This device already has a passkey for you.
passkey-wrong-address = Passkeys don’t work at this address. Open the site at its own address.
passkey-unsupported = This browser can’t use passkeys. Use another way, or another browser.
passkey-other = That didn’t work. Please try again in a moment.
passkey-needs-script = Passkeys need JavaScript. Turn it on in your browser.
passkey-wait = You’ve tried many times. Please wait a few minutes.
passkey-too-late = That took too long. Please try again.
passkey-wrong = That passkey doesn’t work here. Please try another one.
passkey-copied = That passkey was refused, because someone may have copied it. Use another way in, and then remove it.
passkey-none = You have no passkey here.
passkey-not-made = The passkey couldn’t be made. Please try again.
passkey-added = Your passkey is ready.
passkey-added-codes = Your passkey is ready. Now save your recovery codes.
passkey-removed = The passkey doesn’t work here any more. You can delete it from your device too.
passkey-last = That’s your only way in. Add another passkey or a password first.
passkey-not-there = You have no such passkey.
passkeys-full = You have as many passkeys as one person can. Remove one first.
passkey-name = Name
passkey-name-help = So that you recognize it, such as “My phone”.
new-passkey = Add a passkey
new-passkey-make = Make the passkey
remove-passkey = Remove { $name }
add-a-passkey = You’re signed in. Add a passkey, so that you can sign in by yourself next time.
passkeys-off-title = Passkeys don’t work at this address
passkeys-off-text = They need HTTPS and a domain name. A password works here.
passkeys-off-profile = Passkeys need HTTPS and a domain name, and this site doesn’t have them yet.
codes = Recovery codes
new-codes = Get new recovery codes
codes-title = Save your recovery codes
codes-text = If you lose your passkey or forget your password, each of these signs you in once. Print them, or keep them in a password manager. You can’t see them again.
codes-type-one = Type one of them, to show that you have them
codes-not-yet = They work once you’ve done this.
codes-old = Then these work, and your old ones stop.
codes-done = I’ve saved them
codes-saved = Your recovery codes are saved.
codes-not-one = That isn’t one of the codes. Copy one exactly as it is.
codes-too-late = That took too long. Here are new codes.
codes-left = { $count ->
    [0] You have none. Without them, only whoever runs the server can let you in if you lose your passkey or forget your password.
    [one] You have 1 left. It signs you in once if you lose your passkey or forget your password.
   *[other] You have { $count } left. Each signs you in once if you lose your passkey or forget your password.
}
needs-way-in-title = You can’t sign in by yourself yet
needs-way-in-text = Without a passkey or a password, you need a new link from the server each time you sign in.
needs-codes-title = { $count ->
    [0] You have no recovery codes
    [one] You have 1 recovery code left
   *[other] You have { $count } recovery codes left
}
needs-codes-text = They let you in if you lose your passkey or forget your password.
proxy-title = Is there a proxy in front of this site?
proxy-text = This page reached the server through { $address }, in the way proxies pass pages on. The server doesn’t trust that address.
proxy-if-yours = If it’s your proxy, whoever runs the server should put its address in TRUSTED_PROXIES. Until then, all visitors share one limit for signing in, and a stranger can use it up.
proxy-if-not = If it isn’t, or you aren’t sure, change nothing. Your site works, and trusting the wrong address is worse.

## Passwords
password = Password
password-new = Choose a password
password-help = At least 12 characters. A few random words are easy to remember.
password-show = Show the password
password-use = Use a password instead
passkey-use = Use a passkey instead
password-about = For devices that have no passkeys. You can have both.
password-yours = Your password
password-since = Chosen { $date }
password-add = Add a password
password-change = Change your password
password-change-text = Your other browsers are signed out when you do.
password-save = Save the password
password-remove = Remove your password
password-needed = Choose a password first.
password-too-short = That’s too short. Use at least 12 characters.
password-too-long = That’s too long. Use at most 500 characters.
password-common = Many people use that one, so it’s easy to guess. Try a few random words.
password-about-you = That’s too easy to guess from your name, your address or the site’s name. Try a few random words.
password-unencrypted = The connection to this site isn’t encrypted, so others on the same network may be able to read your password.
password-wrong = That address and password don’t match. Check them, and try again.
password-wrong-here = That isn’t your password. Check it, and try again.
password-added = Your password is ready.
password-added-codes = Your password is ready. Now save your recovery codes.
password-changed = Your password is changed, and your other browsers are signed out.
password-removed = Your password is removed, and your other browsers are signed out.
password-last = That’s your only way in. Add a passkey first.
password-not-there = You have no password.
add-a-password = You’re signed in. Add a password, so that you can sign in by yourself next time.
changed-on = changed { $date }

## The start page
home-title = Welcome, { $name }
home-text = Nothing has happened on your site yet.

## Users
invite = Invite someone
invite-text = You get a link to send them. It works once, for 7 days.
invite-make = Make the link
their-email = Their email address
already-a-user = Someone with this address is a user already.
choose-a-role = Choose a role.
invited-title = The invitation is ready
invited-text = Send this link yourself. You can’t see it again when you leave this page.
invited-link = The link
invite-email = Send it by email
invite-email-help = You also get the link, in case the email doesn’t arrive.
invited-emailed = The invitation is on its way to { $email }. If it doesn’t arrive, send this link yourself. You can’t see it again when you leave this page.
invitation-email-subject = You’re invited to { $site }
invitation-email-text = { $name } has invited you to { $site }. Open this link to accept:

    { $link }

    It works once, for 7 days. If you don’t know what this is about, you don’t have to do anything.
invitations = Invitations
works-until = works until { $date }
cancel-invitation = Cancel the invitation for { $email }
invitation-cancelled = The invitation doesn’t work any more.
invitation-not-there = That invitation is gone already.
last-signed-in = Last signed in
invitation-title = You’re invited to { $site }
invitation-accept = Accept with a passkey
invitation-accept-plain = Accept the invitation
invitation-over-title = This invitation doesn’t work any more
invitation-over-text = It has been used, cancelled, or is too old. Ask for a new one.
welcome-codes = Welcome. Save your recovery codes, and you’re done.
role-changed = The role is changed.
own-role = This is your own role. With a smaller one, you may not be able to change it back.
last-administrator = The site needs an administrator, and this is the only one. Make someone else an administrator first.
remove-user = Remove from the site
remove-user-ask = Remove { $name }?
remove-user-text = { $name } is signed out everywhere, and can’t sign in again. What they have written stays, with their name.
user-removed = { $name } is removed from the site.
role-contributor = Contributor
role-subscriber = Subscriber
role-administrator-more = Can do everything, also with users and settings.
role-editor-more = Writes and publishes, also what others have written.
role-author-more = Writes and publishes their own posts.
role-contributor-more = Writes posts, and someone else publishes them.
role-subscriber-more = Has a profile, and nothing else.

## Your browsers
browsers = Where you’re signed in
browser-on-system = { $browser } on { $system }
this-browser = This browser
added-on = Added { $date }
used-on = last used { $date }
sign-out-browser = Sign out { $name }
sign-out-others = Sign out everywhere else
browser-signed-out = That browser is signed out.
others-signed-out = You’re signed out everywhere else.

## What visitors see around the content of a site
site-skip = Skip to the content
site-menu = Main menu
site-open-menu = Menu
site-close-menu = Close
site-new-tab = (opens in a new tab)
site-more-under = More under { $name }
site-footer-menu = Footer menu
site-home = Home
site-more = More posts
site-older = Older posts
site-newest = Newest posts
site-posts = Posts
site-no-posts = Nothing here yet.
site-pages = Pages
site-every-address = Every address
site-missing-title = Nothing here
site-missing-text = This address has no page. It may have moved, or the address may have a typo.
site-to-front = Go to the front page
site-back-to = Back to “{ $title }”
site-form-on-title = Go on to { $host }
site-form-on-text = The next step is at { $host }, which is another site than this one.
site-form-on = Go on to { $host }
site-form-away-title = This can’t be sent right now
site-form-away-text = Nothing was sent. Go back and try again in a while. Most browsers keep what you wrote.
site-form-changed-title = This form has changed
site-form-changed-text = Nothing was sent. Open the page again and fill in the form as it is now.
site-form-elsewhere-title = This didn’t come from the page with the form
site-form-elsewhere-text = Nothing was sent. Open the page and fill in the form there.
site-form-slow-title = That was a lot at once
site-form-slow-text = Nothing was sent. Wait ten minutes, go back and try again.
site-example-title = The title of a post
site-example-text = Here is the text of the post or the page. It’s only an example, until you have published something.
site-example-author = Ann Example
no-title = No title

## Posts and pages
status-pending = Waiting for review
status-scheduled = Scheduled
status-private = Private
status-trash = In the trash
new-post = New post
new-entry = New
search-in = Search in { $name }
filter-author = Show by author
author-anyone = By anyone
author-you = By you
any-language = Every language
sort = Order
sort-changed = Last changed first
sort-created = Newest first
show = Show
show-all = Show all
newer = Newer
older = Older
restore = Restore
delete = Delete for good
unpublish = Take off the site
choose-first = Select something first.
found-nothing = Nothing found
found-nothing-text = Try other words, or show everything.
trash-empty = The trash is empty
nothing-written = Nothing here yet
nothing-written-text = What you write is a draft until you publish it.
delete-ask = { $count ->
    [one] Delete this for good?
   *[other] Delete these { $count } for good?
}
delete-lasts = You can’t undo it, and the history goes too.
done-publish = { $count ->
    [one] 1 is published.
   *[other] { $count } are published.
}
done-unpublish = { $count ->
    [one] 1 is off the site.
   *[other] { $count } are off the site.
}
done-trash = { $count ->
    [one] 1 is moved to the trash.
   *[other] { $count } are moved to the trash.
}
done-restore = { $count ->
    [one] 1 is a draft again.
   *[other] { $count } are drafts again.
}
done-delete = { $count ->
    [one] 1 is deleted for good.
   *[other] { $count } are deleted for good.
}
one-publish = It’s published.
one-unpublish = It’s off the site, and is a draft now.
one-discard = The changes are thrown away.
one-trash = It’s in the trash.
one-restore = It’s a draft again.
changed-since = Someone has changed this since you opened it. Look at it again first.
address-taken = Something else has that address. This one is free: { $free }
address-taken-now = Something else has that address. Choose another one.
address-wrong = Use lowercase letters, digits and hyphens.
field-missing = Fill in “{ $field }” first.
field-wrong = “{ $field }” has a value that doesn’t fit.
too-much = { $minutes ->
    [one] You have done a lot in a short time, and this wasn’t done. Please wait a minute, and try again.
   *[other] You have done a lot in a short time, and this wasn’t done. Please wait { $minutes } minutes, and try again.
}
needs-title = It needs a title or a heading with letters or numbers before it can be published. Its address is made from that.
above-unpublished = The page above this one has no address yet. Publish that one first.
in-trash-first = This is in the trash. Restore it first.
not-possible = That can’t be done now.

## The page where you write
title = Title
title-hint = Title
write-hint = Write here
content = Content
needs-script = Writing needs JavaScript. Turn it on in your browser.
nothing-yet = Nothing is written yet.
saving = Saving
not-saved = Not saved
offline-title = You’re offline
offline-text = What you write is kept in this browser, and saved when the connection is back.
offline-kept = The site doesn’t answer. What you write is kept in this browser.
offline-unkept = This browser can’t keep what you write. Leave this page open until it’s saved.
stopped-title = This isn’t being saved
signed-out-text = You’re signed out. Sign in in another tab, and then try again. What you wrote is kept in this browser.
other-person-text = Somebody else is signed in in this browser now, so nothing more is saved from this page. Sign in as yourself in a new tab, and it goes on. What you’ve done is kept in this browser.
may-not-text = You may not change this any more. Copy what you want to keep.
gone-text = Someone has deleted this. Copy what you want to keep.
in-trash-text = Someone has moved this to the trash. Restore it to go on writing. What you wrote is kept in this browser.
save-failed-text = The site couldn’t save this. What you wrote is kept in this browser.
overwritten-title = You wrote over something new
overwritten-text = { $name } changed the same text while you were writing. This is what it said:
overwritten-own = You changed the same text in another window. This is what it said:
overwritten-ai = { $name } (AI) changed the same text while you were writing. This is what it said:
overwritten-someone = Someone else
overwritten-removed = It was removed.
stranded-title = Something you wrote before isn’t here
stranded-text = This browser has kept it since the last time, and it can’t be put back by itself. Copy what you need. When you close this message, it’s gone from the browser.
see-history = See the history
view-page = See it on the site
restored-text = What you wrote last time in this browser hadn’t been saved. It’s back, and is being saved now.
too-long = This is too much for one page. Shorten it to save the rest.
too-much-text = You have saved a lot in a short time. What you write is kept in this browser, and saved as soon as the site takes more.
disk-full-title = There’s no room left
disk-full-text = The disk that the site is on is almost full, so this wasn’t saved. Delete pictures that you don’t need and empty the trash, and there’s room again.
disk-full-kept = The disk that the site is on is almost full. What you write is kept in this browser. Delete pictures that you don’t need and empty the trash, and save again.
cant-edit-this = This part can’t be edited here yet. It stays as it is.
built-part = Made with the website builder. You can write its texts here. Everything else stays as it is.
built-heading = Heading
built-text = Text
built-item = List item
built-button = Button
built-link = Link
moved-up = Moved up
moved-down = Moved down
publish-changes = Publish changes
undo-clashed = Somebody else has changed the same thing since, so it can’t be undone.
undone-step = Undone
redone-step = Done again
status-help-draft = Only people who work on the site see it.
status-help-published = Visitors see it.
status-help-changed = Visitors see it without the newest changes.
status-help-trash = Restore it to change it.
status-help-other = Visitors don’t see it.
by-author = Written by { $name }
published-on = Published
address-help = If you leave it empty, it’s made from the title or the first heading when you publish.
address-change-help = If you change it, the old address leads to the new one when you publish.
later-fields = Can’t be filled in here yet: { $names }
row-add = Add to { $name }
row-add-above = Add above
row-add-pictures = Add pictures
row-add-file = Choose a file
row-find = Search by name
row-which = What do you want to add?
rows-drop = You can drop files here too.
rows-full = { $count ->
    [one] There’s only room for one.
   *[other] There’s only room for { $count }.
}
rows-fold = Fold all
rows-open = Open all
row-empty = Empty
row-number = Row { $number }
row-at = { $name }, number { $at } of { $count }
row-move = Move { $name }
row-copied = { $name } is duplicated.
row-gone = { $name } is removed.
row-remove = Remove
row-lands-after = After { $name }
row-lands-first = At the top
row-lands-nowhere = There’s only room for { $count } here.
row-wrong = Something in this row isn’t right.
row-decoration = Only decoration
row-undescribed = No description
row-picture-gone = It’s no longer in the library.
row-file = A file
row-sending = Uploading { $name }
row-not-sent = It wasn’t uploaded. Check that you’re online.
row-pointed-gone = This is no longer on the site.
row-pointed-hidden = Something you can’t see
choose = Choose
link-address = Address
link-words = Text
link-shown = Text to show
yes = Yes
discard = Throw away the changes
discard-ask = Throw away the changes?
discard-text = Everything changed since it was published goes away, for everyone. You can still find it in the history.
more-actions = More
style-level = Heading { $level }
format-numbers = Numbered list
format-in = Indent
format-out = Outdent
format-up = Move up
format-down = Move down
format-redo = Redo
link-add = Link
link-remove = Remove the link
link-wrong = Write a web address, an email address, or an address on this site that starts with /.
done = Done
keys = Keyboard shortcuts
keys-leave = Tab goes on to the next field.
key-new = New paragraph
key-line = New line in the same paragraph
preview-note = Preview. Only people who work on the site see this.
preview-plugins = Your plugins may change this page a little for visitors.
preview-back = Back to editing

## The history
history-create = Made
history-edit = Edited
history-publish = Published
history-unpublish = Taken off the site
history-discard = Threw away the changes
history-trash = Moved to the trash
history-restore = Restored
history-undo = Took back a change
history-keep = Kept what AI tools changed
history-delete = Deleted for good
history-follow = Changed together with another language
show-change = What changed
hide-change = Hide
change-first = This is where it began.
change-nothing = Nothing in the text changed.
was = Before
now = After
part-block = Text
part-added = added
part-removed = removed
part-moved = moved
part-order = In another order
part-marks = bold or italics changed
part-links = link changed
link-on = Link on
link-goes-to = goes to { $host }
link-none = No link
part-style = style changed
value-empty = Nothing
value-not-there = It’s removed
value-yes = Yes
value-no = No
undo-change = Take back this change
undo-sitting = Take back the whole sitting
undo-sitting-help = A sitting is everything the same person or tool did without a 30-minute break, also on other pages.
undone = It’s taken back. That is a change too, so you can take it back again.
undo-refused-title = This can’t be taken back by itself
undo-refused-text = Someone has changed the same parts since. Nothing is changed. Here are both, so that you can decide.
is-now = Now
would-be = If taken back
open-to-edit = Open it, and change it yourself

## The start page, when there is something on the site
home-waiting = Not published yet
home-recent = Last changed

## Settings, and the AI tools that are connected
ai-connections = AI connections
ai-connections-text = Connect Claude or another AI tool, and ask it to write and change things on your site. You see what it does, and can undo what it changes in your content.
connection-address = The address to paste into the tool
connection-https-title = AI tools can’t connect yet
connection-https-text = The site needs HTTPS and an address of its own. Whoever runs the server sets it as APP_URL.
connection-local-title = Only programs on this computer reach this address
connection-local-text = Claude Code can connect. Claude, ChatGPT and Gemini in the browser can’t, because they need a public address with HTTPS.
how-to-connect = How to connect
how-to-connect-text = These steps come from the tools’ own help pages. The names of things change now and then.
how-claude-1 = Open Claude in the browser. Go to Customize, and then Connectors.
how-claude-2 = Choose Add, and then Add custom connector.
how-claude-3 = Paste the address above, and choose Add.
how-claude-4 = Choose Connect. You come back here, and decide what Claude may do.
how-code-1 = Run this in a terminal:
how-code-2 = Then sign in with this. Your browser opens, and you decide what Claude Code may do:
how-code-3 = Start Claude Code, and ask it for something on my-site.
how-chatgpt-1 = Open ChatGPT in the browser. Go to Plugins, and add a custom MCP server. In a workspace, an administrator may have to allow it first.
how-chatgpt-2 = Give it a name, paste the address above, and choose OAuth.
how-chatgpt-3 = Connect. You come back here, and decide what ChatGPT may do.
how-gemini-1 = Open Gemini in the browser. Go to Settings, and then Connected Apps. For now, Google offers this only in the US and in English.
how-gemini-2 = Add a custom app, and paste the address above.
how-gemini-3 = Connect. You come back here, and decide what Gemini may do.
your-connections = Your connections
no-connections = Nothing is connected yet.
others-connections = Other people’s connections
connection-of = { $tool }, for { $name }
connection-from = from { $host }
this-computer = a program on this computer
connection-last-used = last used { $date }
connection-renew-by = renew by { $date }
connection-manage = Change
connection-manage-one = Change { $tool }
disconnect = Disconnect
disconnect-one = Disconnect { $tool }
disconnected = { $tool } is disconnected, and can’t do anything here any more.
connection-not-there = That connection was over already.
connections-full = You have { $most } connections, which is the most one person can have. Disconnect one first.
right-read = Read content
right-read-help = Also drafts.
right-write = Write in drafts
right-write-help = And make new ones. Visitors see nothing before it’s published.
right-trash = Move to the trash
right-trash-help = You can restore it. Nothing is deleted for good.
right-upload = Upload pictures and fonts
right-upload-help = Pictures go into the library, marked as put there by AI, and you can remove them. Only administrators can add fonts.
right-upload-off = Your role can’t upload pictures.
right-templates = Work on templates
right-templates-help = The header, the footer and what else is around every page. The pages say the same as before.
right-templates-off = Your role can’t change templates.
right-css = Write CSS
right-css-help = For a page or an element, in drafts. If it can publish too, also for the whole site.
right-css-off = Only an administrator can allow this.
right-plugins = Use what plugins have in the API
right-plugins-help = Such as the orders and the customers of a shop. It can change them only if it also may write.
right-types = Make content types
right-types-help = Such as recipes or events, with fields of their own.
right-types-off = Only an administrator can allow this.
right-publish = Publish
right-publish-help = Visitors see it at once.
right-publish-off = This site doesn’t let AI tools publish.
right-publish-where = You can change that under AI connections, in the settings.
right-read-short = reads
right-write-short = writes drafts
right-trash-short = moves to the trash
right-upload-short = uploads pictures and fonts
right-templates-short = works on templates
right-css-short = writes CSS
right-plugins-short = uses what plugins have
right-types-short = makes content types
right-publish-short = publishes
right-nothing = may do nothing
rights = What it may do
rights-limits = It never gets to do more than you can. It can’t change users, sign-in or other connections, and it can’t delete anything for good.
connection-until = When it ends
connection-until-text = Renew it before { $date }. If nobody uses it, it ends on { $unused } already. Each use gives it 7 more days.
connection-renew-now = Renew for 30 days
connection-renewed = The connection is renewed for 30 days.
connected-on = Connected
sent-back-to = Sends people back to
ai-publishing = Publishing by AI tools
ai-publishing-text = Off means that no AI tool can publish or take anything off this site, whatever its connection says. When it’s on, each connection still needs permission.
ai-publishing-allow = AI tools may publish
ai-publishing-on = AI tools can publish now, if their connection has permission.
ai-publishing-off = No AI tool can publish now.

## An AI tool in the browser, which works in an open page of the dashboard. It's asked for here, and not by the tool
ai-in-the-browser = Tool in the browser
ai-asks-publish = Publish “{ $name }”?
ai-asks-publish-help = An AI tool in your browser asks for this. Everyone can see it then. If you didn’t ask the tool to, say no.
ai-asks-publish-yes = Publish
ai-asks-trash = Move “{ $name }” to the trash?
ai-asks-trash-help = An AI tool in your browser asks for this. You can take it out of the trash again. If you didn’t ask the tool to, say no.
ai-asks-trash-live = An AI tool in your browser asks for this. Visitors can’t see it any more then. You can take it out of the trash again. If you didn’t ask the tool to, say no.
ai-asks-trash-picture = An AI tool in your browser asks for this. Pages that use the picture get an empty place. You can take it out of the trash again. If you didn’t ask the tool to, say no.
ai-asks-trash-yes = Move to trash
ai-asks-undo = Take back a change of “{ $name }”?
ai-asks-undo-help = An AI tool in your browser wants to take back something that an AI tool did. That is a change too, so you can take it back again.
ai-asks-undo-yes = Take it back
ai-asks-type = Make the content type “{ $name }”?
ai-asks-type-help = An AI tool in your browser asks for this. It gets a place in the menu, for everyone who works here.
ai-asks-type-yes = Make it
ai-asks-place = Change what “{ $name }” shows?
ai-asks-place-help = An AI tool in your browser wants to choose which menu is there. Everyone who visits the site sees it at once.
ai-asks-place-yes = Change it
ai-asks-no = No

## Connecting an AI tool
join-title = Connect an AI tool?
join-text = It wants to work with this site as you ({ $email }).
join-title-api = Let a program use this site?
join-text-api = It wants to use the site’s API as you ({ $email }).
join-name = It calls itself
join-no-name = It gives no name
join-name-from = { $host } says so.
join-name-unchecked = Nobody has checked that.
join-goes-to = Your answer goes to
join-false-title = This may not be { $name }
join-false-text = It uses that name, but it belongs to { $host }. Connect it only if you know what it is.
join-false-computer = A program on your computer uses that name. Connect it only if you started it yourself just now.
join-computer-title = This is a program on your computer
join-computer-text = Connect it only if you started it yourself just now.
join-ends = You must renew it within 30 days, and you can end it at any time.
join-no = Don’t connect
join-problem-title = This can’t be connected
join-no-https = AI tools can’t connect to this site yet, because it has no address of its own with HTTPS.
join-over = This took too long, or was started in another browser. Start again in the AI tool.
join-not-registered = This site doesn’t know the tool any more. Remove the connection in the AI tool, and add it again.
join-no-document = The tool says who it is on a page of its own, and that page can’t be read or isn’t right. Try again later.
join-no-way-back = The tool wants to send you to an address that isn’t its own. Nothing is connected. If someone sent you a link that led here, don’t use it.
join-wrong = The tool asked in a way that this site doesn’t understand.
join-other-site = The tool asked for another site than this one. Check that the address in the tool is right.
join-back = Back to { $host }
preview-over-title = This preview is over
preview-over-text = Preview links work for 15 minutes. Ask the AI tool for a new one.
preview-shared-note = Preview. Visitors don’t see this.
preview-shared-open = Open in the dashboard

## Changes by AI and by others, while a page is open
live-said = This page is up to date with what someone else just changed.
meanwhile = Someone else has changed this in the meantime
meanwhile-empty = nothing
meanwhile-take = Use theirs
meanwhile-keep = Keep mine
meanwhile-gone = What you had open isn’t there any more. Someone else has changed or removed it.
meanwhile-gone-typed = What you wrote is still here, so you can copy it.
meanwhile-plain = Someone else has changed this in the meantime, so nothing is saved yet. You see what they wrote under each field that you both changed. Save again to keep what is in the fields.
meanwhile-not-saved = It isn’t saved. What you wrote is still here, so you can copy it.
meanwhile-theirs = Someone else wrote:
heard-change = { $name } changed this page.
marks = Changes by AI
review-text = Read them, and keep or undo each one.
mark-by = Connected by { $name }
mark-by-in-browser = In the browser of { $name }
mark-added = added this
mark-removed = removed this
mark-moved = moved this
mark-text = changed the text
mark-link = changed a link
mark-setting = changed how it looks
mark-value = changed this
mark-clash-title = It changed again
mark-clash-text = Someone changed the same thing after you saw it, so nothing was done. Look at it as it is now, and decide again.
kept = Kept

## What AI tools did, on the start page
home-ai = AI tools since you were last here
home-ai-first = What AI tools did
home-ai-times = { $count } changes
home-ai-all = Event log

## The Event log
log-search = Search in titles
log-what = What
log-what-any = Everything
log-what-content = Content
log-what-sign-in = Signing in
log-what-users = Users
log-what-settings = Settings
log-what-connections = AI connections
log-what-plugins = Plugins
log-what-refused = Not allowed
log-person = Who
log-person-any = Everyone
log-through = How
log-through-any = People and AI tools
log-through-people = People themselves
log-through-ai = AI tools
log-happened = What happened
log-who = Who
log-when = When
log-for = for { $name }
log-times = { $count } times
log-someone = Someone who has left
log-server = The server
log-entry-hidden = Something you can’t see
log-nothing-text = Nothing in the last 12 months fits this.
log-kept = The log goes back 12 months. Nobody can change or delete single lines.
log-other = Changed something
log-create-type = Made a content type
log-change-type = Changed a content type
log-discard-type = Threw away the draft of a content type
log-publish-type = Published a content type
log-delete-type = Deleted a content type
log-change-design = Changed the design of the site
log-signed-in = Signed in
log-confirmed = Confirmed who they are
log-confirm-failed = Couldn’t confirm who they are
log-second-step-failed = Failed the second step when signing in
log-signed-out-everywhere = Signed out all other browsers
log-sign-in-link-made = A sign-in link was made on the server
log-passkey-added = Added a passkey
log-passkey-removed = Removed a passkey
log-passkey-refused = A passkey was refused, because it may have been copied
log-password-added = Added a password
log-password-changed = Changed their password
log-password-removed = Removed their password
log-sign-in-failed = Couldn’t sign in
log-two-factor-on = Turned on the second step
log-two-factor-off = Turned off the second step
log-app-added = Added an authenticator app
log-app-removed = Removed an authenticator app
log-recovery-codes-added = Made recovery codes
log-recovery-codes-replaced = Made new recovery codes
log-recovery-code-used = Used a recovery code
log-user-invited = Invited someone
log-invitation-cancelled = Cancelled an invitation
log-invitation-accepted = Accepted an invitation
log-role-changed = Changed the role of a user
log-user-removed = Removed a user
log-name-changed = Changed their name
log-site-set-up = Set up the site
log-site-restored = Restored the site from a backup
log-site-downloaded = Downloaded the whole site
log-everyone-signed-out = Signed everyone out
log-old-copy-deleted = Deleted an old copy from before an upgrade
log-replaced-site-deleted = Deleted an old site that a backup had replaced
log-ai-publishing-on = Let AI tools publish
log-ai-publishing-off = Stopped AI tools from publishing
log-contact-on = Let the site be counted by componentor.com
log-contact-off = Stopped the site from being counted by componentor.com
log-update-started = Asked for a new version:
log-updated = Installed a new version:
log-update-failed = A new version didn’t work:
log-going-back-started = Asked to go back to version
log-went-back = Went back to version
log-going-back-failed = Couldn’t go back to version
log-update-checks-on = Let the site ask for new versions
log-update-checks-off = Stopped the site from asking for new versions
log-patches-on = Let small updates install themselves
log-patches-off = Stopped small updates from installing themselves
log-connection-added = Connected an AI tool
log-connection-changed = Changed what an AI tool may do
log-connection-renewed = Renewed the connection of an AI tool
log-connection-ended = Disconnected an AI tool
log-connection-stolen = A connection ended, because its key may have been stolen
log-plugin-installed = Installed a plugin:
log-plugin-updated = Updated a plugin:
log-plugin-on = Turned on a plugin:
log-plugin-off = Turned off a plugin:
log-plugin-went-back = Went back to an earlier version of a plugin:
log-plugin-removed = Removed a plugin:
log-plugin-brought-back = Brought back a plugin:
log-plugin-paused = Paused a plugin that kept failing:
log-plugin-resumed = Let a paused plugin go on:
log-plugin-failed = A plugin couldn’t be used:
log-plugin-key-approved = Trusted a new key, for a plugin:
log-plugin-key-withdrawn = Stopped trusting a key for plugins:
log-plugin-settings = Changed the settings of a plugin:
log-plugin-copied = Took a copy of what a plugin has kept:
log-personal-data-copied = Took a copy of what the plugins have about a person
log-personal-data-deleted = Deleted what the plugins have about a person
log-plugin-key = the key “{ $name }”
log-plugin-key-off = the key “{ $name }”, which turned off { $plugins }
log-plugin-may = may do: { $what }
log-plugin-nothing = asks for nothing
log-with-passkey = with a passkey
log-with-password = with a password
log-with-app = with an authenticator app
log-with-recovery-code = with a recovery code
log-with-invitation = with an invitation
log-with-setup = when the site was set up
log-with-server-link = with a link from the server
log-with-componentor = with componentor.com
log-picture-upload = Uploaded a picture:
log-picture-change = Changed what describes a picture:
log-picture-replace = Replaced a picture:
log-picture-bring-back = Brought back an earlier version of a picture:
log-picture-trash = Moved a picture to the trash:
log-picture-restore = Restored a picture:
log-picture-delete = Deleted a picture for good:
log-refused-find = Wasn’t allowed to search
log-refused-read = Wasn’t allowed to read
log-refused-history = Wasn’t allowed to see the history
log-refused-preview = Wasn’t allowed to preview
log-refused-create = Wasn’t allowed to make something new
log-refused-edit = Wasn’t allowed to edit
log-refused-discard = Wasn’t allowed to throw away changes
log-refused-publish = Wasn’t allowed to publish
log-refused-unpublish = Wasn’t allowed to take off the site
log-refused-trash = Wasn’t allowed to move to the trash
log-refused-restore = Wasn’t allowed to restore
log-refused-delete = Wasn’t allowed to delete
log-refused-use-picture = Wasn’t allowed to see the pictures
log-refused-upload-picture = Wasn’t allowed to upload a picture
log-refused-change-picture = Wasn’t allowed to change a picture
log-refused-replace-picture = Wasn’t allowed to replace a picture
log-refused-trash-picture = Wasn’t allowed to move a picture to the trash
log-refused-restore-picture = Wasn’t allowed to restore a picture
log-refused-delete-picture = Wasn’t allowed to delete a picture
log-refused-create-type = Wasn’t allowed to make a content type
log-refused-change-type = Wasn’t allowed to change a content type
log-refused-discard-type = Wasn’t allowed to throw away the draft of a content type
log-refused-publish-type = Wasn’t allowed to publish a content type
log-refused-delete-type = Wasn’t allowed to delete a content type
log-refused-users = Wasn’t allowed to change users
log-refused-settings = Wasn’t allowed to change the settings
log-refused-connections = Wasn’t allowed to end someone else’s connection
log-refused-plugins = Wasn’t allowed to change the plugins
log-refused-other = Wasn’t allowed to do something

# Uploading pictures. `upload-broken` and those after it are also in the answers of the API.
upload-broken = The connection was lost before the whole file was here. Try again when you have a better one.
upload-not-fetched = We couldn’t find a picture at this address. It works when the address is public, starts with https:// and leads straight to a picture. You can also send the file itself.
upload-no-place = You already have many pictures on their way. This one can go as soon as one of them is done.
upload-disk-full = The server’s disk is almost full, so there’s no room for this picture right now. Try again in ten minutes. If it’s still full then, delete pictures that you don’t need and empty the trash, or ask whoever takes care of the server to make room.
upload-paused = Two of your pictures took longer than we can wait, so uploading takes a break. You can go on in { $minutes ->
    [one] a minute
   *[other] { $minutes } minutes
}. Saving those two again in a picture program usually helps.
upload-no-room = The library is full. Delete pictures that you don’t need and empty the trash, and there’s room again.
video-not-one = We couldn’t find a video in this file. MP4 works.
video-not-everywhere = Some browsers can’t play this video. Save it as MP4 with H.264, which all of them can. On an iPhone, that is “Most compatible” under Camera and Formats.
video-broken = This video ends in the middle, or something in it is broken. Save it once more, and try again.
picture-not-one = We couldn’t find a picture in this file. JPEG, PNG, WebP, GIF and SVG work.
picture-heic = HEIC only shows on some devices. Save the picture as JPEG, and everyone can see it.
picture-other-format = This kind of picture only shows in some browsers. Save it as JPEG or PNG, and everyone can see it.
picture-tiff = TIFF files and raw files from cameras don’t show in browsers. Save the picture as JPEG, and everyone can see it.
picture-document = This is a document with pictures in it. Save the page or picture that you want as JPEG or PNG, and upload that.
picture-compressed = This file is packed. Unpack it, and upload the pictures that are in it.
picture-too-large = A file can have up to { $most } MB, and this one has more. Make it a bit smaller, and it will fit.
picture-too-many-pixels = This picture has { $width } × { $height } pixels, and there’s room for { $most } million in all. Make it a bit smaller, and it will fit.
picture-too-heavy = This picture has { $width } × { $height } pixels, which is more than this server has memory for. With { $most } million pixels in all, or as an ordinary JPEG, it will fit.
picture-too-much-motion = { $frames ->
    [one] This moving picture is larger than there’s room for.
   *[other] This moving picture has { $frames } pictures, and together they are more than there’s room for.
} Make it shorter or smaller, and it will fit.
picture-too-narrow = This picture is so long and narrow that browsers can’t show it. Crop it, and try again.
picture-print-colors = This picture has colors for print (CMYK), and they look wrong on a screen. Save it with RGB colors, and it will look right.
picture-cut-off = The end of this file seems to be missing. Copy or download it again, and try once more.
picture-damaged = We couldn’t read all of this file. Open it in a picture program and save it again. That often helps.
picture-unusual = This is a rare kind of picture file that we can’t read yet. Save it as an ordinary JPEG or PNG, and it will work.
picture-too-slow = This picture took longer than we can wait, perhaps because the server is busy. Try again in a moment, or make it smaller or simpler.
picture-no-memory = The server couldn’t finish this picture. Try again in a moment. If that doesn’t help, open it in a picture program and save it again, or make it smaller.
drawing-script = It has a script inside{ $line ->
    [0] { "" }
   *[other] , on line { $line }
}
drawing-event-handler = It runs code when someone opens or points at it{ $line ->
    [0] { "" }
   *[other] , on line { $line }
}
drawing-code-link = It has a link that runs code{ $line ->
    [0] { "" }
   *[other] , on line { $line }
}
drawing-web-page = It has a piece of a web page inside{ $line ->
    [0] { "" }
   *[other] , on line { $line }
}
drawing-external = It gets something from another address{ $line ->
    [0] { "" }
   *[other] , on line { $line }
}
drawing-embedded-file = It has a file inside that isn’t a picture{ $line ->
    [0] { "" }
   *[other] , on line { $line }
}
drawing-document-type = It has an unusual document type{ $line ->
    [0] { "" }
   *[other] , on line { $line }
}
drawing-definitions = It uses short names for other things, which not all browsers follow{ $line ->
    [0] { "" }
   *[other] , on line { $line }
}
drawing-loop = A part of it contains itself{ $line ->
    [0] { "" }
   *[other] , on line { $line }
}
drawing-too-deep = It has very many parts inside each other{ $line ->
    [0] { "" }
   *[other] , on line { $line }
}
drawing-too-much = It has more than all browsers can show quickly, such as text, effects, pictures or very many shapes{ $line ->
    [0] { "" }
   *[other] , on line { $line }
}
drawing-huge-effect = It has an effect that browsers would be slow to show{ $line ->
    [0] { "" }
   *[other] , on line { $line }
}
drawing-advice-scripts = We leave these out to keep your visitors safe. Save the drawing again without scripts, or ask whoever made it.
drawing-advice-external = Put everything inside the drawing, and it will work.
drawing-advice-text = Some programs write text this way. Turn the text into shapes and save it again, and it will work.
drawing-advice-embedded = Save what is inside it as PNG or JPEG, or leave it out, and it will work.
drawing-advice-plain = Save it as plain SVG, without extras for a drawing program, and it will work.
drawing-advice-simpler = Save it as PNG, and it will look the same.

# The library of pictures (record 0009).
menu-media = Media
media-show = Show
search-media = Search pictures
search-none = No pictures match.
uploaded-by = Uploaded by
moving = Moving
no-description = No description
library-empty = No pictures yet
library-empty-more = Drop some here, or choose them.
space-used = Space used
space-of = { $used } of { $all } used
space-taken = { $used } used
files = { $count ->
    [one] 1 picture
   *[other] { $count } pictures
}
trash-used-title = Some of these are in use
trash-used-text = These pages show an empty place until you restore them. You have 30 days.
used-more = { $count ->
    [one] 1 more
   *[other] { $count } more
}
not-done = That didn’t work. Try again.

# Uploading.
upload = Upload
uploading = Uploading
drop-here = Drop pictures here
drop-or-choose = or choose files
drop-now = Drop to upload
ways-file = Choose a file
ways-camera = Take a photo
ways-album = Choose from the album
uploads-left = { $count ->
    [one] 1 picture left
   *[other] { $count } pictures left
}
uploads-over = Done
upload-progress = Progress for { $name }
upload-cancel = Cancel { $name }
upload-cancel-all = Cancel all
upload-remove = Remove { $name } from the list
upload-of = { $done } of { $all } MB
upload-making = Making sizes for all screens
upload-waiting = Waiting in line
upload-broke = The connection was lost
upload-failed = Something went wrong here, and the picture isn’t uploaded yet. Try again.
picture-drawn = Some browsers would show this drawing slowly or differently, so we saved it as a sharp picture.
picture-made-smaller = We made the picture smaller so it fits: { $width } × { $height }.
upload-same = Already here, as “{ $name }”
upload-left-out = We left out something in the drawing, such as a font. Check that it still looks right.
upload-files = Pictures to upload
upload-files-help = You can choose several. Each can have { $most } MB, and all of them together { $together } MB.
upload-too-much = There’s room for { $most } MB at a time, and these files have more together. Choose a few now and the rest after.
upload-done = { $count ->
    [one] 1 picture is uploaded.
   *[other] { $count } pictures are uploaded.
}

# One picture.
picture-about = About the picture
picture-newer = Newer picture
picture-older = Older picture
picture-stop = Stop the movement
picture-play = Play
description = Description
description-help = Say what it shows, for those who can’t see it.
only-decoration = Only decoration
caption = Caption
pages-using = Used on
used-nowhere = No pages yet.
the-file = The file
uploaded = Uploaded
picture-written-by-ai = { $tool }, wrote what describes this picture.
original = Original
dimensions = Size in pixels
copies = { $count } sizes for visitors
copy-width = { $width } pixels wide
copy-drawing = Visitors get one copy, which fits every screen.
download = Download
download-original = Download the original
hidden-data = { $what ->
    [place] The original says where it was taken
    [camera] The original says which camera took it
   *[both] The original has place and camera data
}
hidden-data-more = Visitors never get it.
replace = Replace
replace-title = Replace “{ $name }”
replace-text = { $count ->
    [0] The old one can be brought back for 30 days.
    [one] The page that uses it gets the new one. The old one can be brought back for 30 days.
   *[other] The { $count } pages that use it get the new one. The old one can be brought back for 30 days.
}
replace-now = Now
replace-new = New
replaced = The picture is replaced
replaced-text = The picture is replaced. You can bring the old one back for 30 days.
earlier-version = Earlier version
earlier-replaced = Replaced
days-left = { $count ->
    [one] 1 day left
   *[other] { $count } days left
}
bring-back = Bring back
brought-back = The earlier version is back.
picture-in-trash = { $days ->
    [one] This picture is in the trash, and is gone for good in 1 day. Restore it to use it or change it.
   *[other] This picture is in the trash, and is gone for good in { $days } days. Restore it to use it or change it.
}
picture-restored = The picture is back in the library.
delete-picture-title = Delete “{ $name }” for good?
delete-picture-text = The original and every copy disappear, and nobody can get them back.
picture-deleted = The picture is deleted for good.

# The trash.
media-trash = Pictures in the trash
trash-title = Move “{ $name }” to the trash?
trash-text = You can restore it for 30 days.
trash-text-used = { $count ->
    [one] This page shows an empty place until you restore it. You have 30 days.
   *[other] These { $count } pages show an empty place until you restore it. You have 30 days.
}
trashed = { $count ->
    [one] The picture is in the trash
   *[other] { $count } pictures are in the trash
}
restored-all = They are back
trash-about = After 30 days, a picture is gone for good, with its original and every copy.
trash-used = { $count ->
    [one] 1 page is missing it
   *[other] { $count } pages are missing it
}
deleted = Deleted
restore-one = Restore { $name }
empty-trash = Empty the trash
empty-trash-title = { $count ->
    [one] Delete 1 picture for good?
   *[other] Delete { $count } pictures for good?
}
empty-trash-text = The originals and every copy disappear, and nobody can get them back.
trash-is-empty = The trash is empty.
delete-for-good = Delete for good

# Pictures in posts and pages.
menu-pictures = Pictures
picture = Picture
picture-main = Main picture
picture-tools = What you can do with the picture
picture-move = Move: drag, or use the arrow keys
picture-moved = Moved
picture-remove = Remove the picture
picture-removed = The picture is removed from the page
picture-gone = “{ $name }” is in the trash. Visitors see nothing here.
width-text = As wide as the text
width-wide = Wider than the text
description-hint = What does it show?
caption-hint = Write a caption
ways-drop = Drop or paste a picture
ways-library = From the library
upload-new = Upload a new one
picker-title = Choose a picture
picker-use = Use it
missing = { $count ->
    [0] All have a description
    [one] 1 without a description
   *[other] { $count } without a description
}
when-shared = When someone shares it
when-shared-more = The main picture is also at the top, and in lists.
choose-picture = Choose a picture
picture-on-top = Show it at the top of the page too
picture-only-shared = Only when it’s shared
picture-for-sharing = Picture for sharing
when-shared-page = People see this where somebody shares a link to the page.
reminder-title = { $count ->
    [one] 1 picture has no description
   *[other] { $count } pictures have no description
}
reminder-text = { $count ->
    [one] Those who can’t see it, and search engines, don’t know what it shows.
   *[other] Those who can’t see them, and search engines, don’t know what they show.
}
publish-without = Publish anyway
picture-is-deleted = This picture is deleted for good. Visitors see nothing here.
picture-replaced = The picture is replaced here
picture-uploaded = The picture is uploaded
picture-not-uploaded = A picture isn’t uploaded yet. Try again, or remove it.
waiting-for-pictures = This goes on when the pictures are uploaded.
may-not-upload = You can use the pictures in the library, but not upload new ones.
pictures-left-out-one = A picture was left out, because it’s on another site. Save it on your device, and add it here.
pictures-left-out = { $count } pictures were left out, because they are on another site. Save them on your device, and add them here.
pictures-lost = A picture was deleted for good before the page was saved, so it’s taken away here.
history-picture-width = Width
history-picture-changed = Another picture
history-picture-unnamed = A picture that is deleted

## New versions (record 0012)
update-waiting = a new version is out
update-withdrawn-mark = this version was withdrawn
update-to = Update to { $version }
update-back-to = Go back to { $version }
update-security = Fixes a security problem
update-by-itself = This is a small update, so it installs itself at a quiet time: when nobody has changed anything for 15 minutes. It waits at most a day for that, and at most an hour if it fixes a security problem. You can also do it now.
update-stuck = This small update should have installed itself, but it hasn’t been possible since { $since }. Somebody may be uploading or making a backup all the time, or it can’t be downloaded. You can install it now.
update-withdrawn = We have withdrawn Componentor { $version }
update-withdrawn-by-itself = Componentor { $newest } is without this. It installs itself within about an hour, and you can also do it now.
update-withdrawn-newer = Componentor { $newest } is without this. Update as soon as you can.
update-withdrawn-back = There’s no newer version without this yet. You can go back to { $version } further down.
update-withdrawn-wait = There’s no newer version without this yet. The site tells you when there is.
update-behind = Componentor { $version } is out, but this site doesn’t get to see it
update-behind-text = componentor.com knows of it, but the signed list from GitHub that the site gets doesn’t have it. Something between the server and GitHub may be holding the list back. Ask whoever runs the server, or download the version from componentor.com.
update-gap-none = The site stays up meanwhile.
update-gap-waits = The site stays up meanwhile. This changes the database, so saving can take a little longer, and in some cases visitors wait for a few seconds.
update-gap-gone = The site is gone for a few seconds, and what you’re writing is kept.
update-if-it-fails = If the new version doesn’t work here, the site goes back to this one by itself.
update-old-starter = The site is gone for a few seconds each time, because the program that you start it with is from before 0.3.0. That one never updates itself. Download the newest version from componentor.com once and start the site with it. From then on it stays up.
update-newest-here = This is the newest version
update-not-asked-yet = Nothing heard about new versions yet
update-none = Componentor { $version } is the newest version.
update-not-heard = We couldn’t hear about new versions. Try again later.
update-not-now = That can’t be done now. Look at the page again.
update-copy-first = Make a copy of the database first, and say here that you have one.
update-copy-exists = I have a copy of the database as it is now
update-copy-why = This can change the database, and Componentor can’t copy this kind of database itself.
update-worked = Updated from { $from } to { $to }.
update-worked-by-itself = Updated from { $from } to { $to } by itself.
went-back = Went back from { $from } to { $to }.
update-failed = Componentor { $to } didn’t work here
going-back-failed = Couldn’t go back to Componentor { $to }
update-as-before = The site runs { $version } as before.
update-detail = What the program said
update-why-download = It couldn’t be downloaded.
update-why-no-room = There isn’t enough room on the disk.
update-why-wrong-file = The file that came isn’t the one we signed, so it was thrown away.
update-why-wrong-program = The program can’t run here, or isn’t what it should be.
update-why-folder = The site can’t write in its folder for versions.
update-why-database = The database couldn’t be brought up to date.
update-why-ended = The new version stopped right after it started.
update-why-silent = The new version didn’t answer.
update-why-bad-answer = The new version answered with an error.
update-why-changed = The program on the disk is missing, or somebody has changed it.
update-why-interrupted = It was interrupted three times.
update-why-unsteady = It worked at first, and then ended with an error three times. What was written meanwhile is kept.
update-why-elsewhere = It couldn’t use the database, its address or its folder here, and the version before could. A small update tries again by itself, a day later at the earliest.
update-why-other-user = The site runs as root, and others can change the program. Run it as the user that the site belongs to.
update-why-withdrawn = We have withdrawn that version.
update-why-other = Something unexpected happened.
update-step-fetching = Downloading
update-step-checking = Checking that it’s ours and runs here
update-step-waiting = Getting ready. What is under way finishes first
update-step-changing = Changing the version
update-meanwhile = This page follows along, and opens again by itself.
update-back-text = What you’ve written since stays. What only { $version } has a place for is put aside for 30 days, and comes back when you update again. Before version 1.0 we can’t promise that this always works, so make a backup first.
update-back-kept = What you’ve written since stays. What only { $version } has a place for stays in the database too. { $before } doesn’t show it, and it’s there again when you update. What { $version } fixed isn’t fixed any more. Before version 1.0 we can’t promise that this always works, so make a backup first.
update-back-small = What you’ve written since stays. The database is the same in both versions. What { $version } fixed isn’t fixed any more, and it doesn’t install itself again.
update-container = This site runs in a container, which is replaced as a whole. Whoever runs the server does this. The tag { $minor } always has the newest small update of { $minor }.
update-container-help = Use the same volume, port and settings as before in the last line. The guide has the whole command.
update-unable-no-key = This program was built without our key, so it can’t tell which versions are ours. Download new versions from componentor.com.
update-unable-no-folder = The server has settings of its own, and they don’t say where to keep new versions. Set APP_BASE_PATH to a folder that the site can write to, and start it again. Or download the new version from componentor.com.
update-unable-not-writable = The site can’t write in its folder storage/programs. Give the user that runs the site the right to. Or download the new version from componentor.com.
update-unable-no-locks = The disk that the site is on can’t lock files, so it isn’t safe to change the version by itself here. Download the new version from componentor.com.
update-unable-no-build = We have no ready program for this kind of computer. Whoever built this one can build the new one.
update-unable-no-starter = This program was built to work on Componentor, so it doesn’t update itself.
update-unable-other-user = The site runs as root, but others can write in its folder, so it doesn’t change its version by itself. Run it as the user that the folder belongs to.
update-choices = How this site updates
update-asks = Ask for new versions
update-asks-help = Four times a day, the site gets a small signed list from GitHub, where our versions are. It says nothing about the site, but GitHub sees the IP address of the server. When it downloads a version, GitHub also sees which one, and for which kind of computer.
update-patches = Install small updates automatically
update-patches-help = Those that fix mistakes and security problems, such as from 0.2.2 to 0.2.3. They never change the database. Larger versions always wait for you.
update-heard = Last asked { $heard }. The list is from { $made }.
update-never-heard = The site hasn’t asked yet. It does so within an hour after it’s set up.
update-look = Look now
update-off-for-server = This is turned off for the whole server, so the site never asks.
update-host = Whoever runs this server updates the site for you
update-host-text = You don’t have to do anything. A backup of the whole site is made before each new version, and if the site doesn’t answer afterwards, it goes back by itself.
update-setup = Small updates that fix mistakes install themselves. You can turn that off under Updates.

## Plugins (record 0018)
plugins-about = Plugins add things to your site. Each one runs apart from the rest of the site, and may only do what is said here.
plugins-none = No plugins yet
plugins-none-text = Nothing is installed until you say so.
plugins-ours = Comes with Componentor
plugins-ours-text = These are ours, and are part of the program. They do nothing until you have approved them.
plugin-look-ours = Install { $name }
plugin-follows = Version { $version } comes with this version of Componentor
plugin-follows-text = See what it wants to do before you use it.
plugins-off = The site runs without its plugins
plugins-off-text = It was started with --without-plugins. Nothing about them has changed, and they’re back when the site is started without that.
plugins-only-ours = Whoever runs this server has chosen that only the plugins that come with Componentor can be used here.
plugins-as-before = The site is as it was before.
plugins-in-folder = In the plugin folder
plugins-in-folder-text = These lie on the server, and aren’t installed. They do nothing until you have approved them.
plugins-development = This is a site in development, so plugins that nobody has signed can be used too.
plugins-removed = Removed
plugin-is-on = On
plugin-is-off = Off
plugin-is-paused = Paused
plugin-version = Version { $version }
plugin-may = What it may do
plugin-turn-on = Turn on
plugin-turn-off = Turn off
plugin-resume = Let it go on
plugin-go-back = Go back to { $version }
plugin-bring-back = Bring back
plugin-deleted-on = It’s deleted for good on { $date }. Until then you can bring it back.
plugin-remove = Remove
plugin-remove-text = { $name } stops at once, and is put aside for 30 days. After that it’s deleted, with everything that you let it do.
plugin-remove-help = If you only want it to stop, turn it off. Then it keeps everything.
plugin-remove-it = Remove { $name }
plugin-update = Version { $version } is in the plugin folder
plugin-update-text = See what it wants to do before you use it.
plugin-look-update = See the new version
plugin-look = See what it wants to do
plugin-add = Add a plugin
plugin-add-text = Only use plugins from people you trust. You see what it wants to do before it’s installed.
plugin-file = The file of the plugin
plugin-file-help = It ends with .tar.gz. Whoever runs the server can also put the plugin in { $folder }.
plugin-no-file = Choose a file first.
plugin-detail = What exactly went wrong
plugin-changing = Getting { $name } { $version } ready
plugin-changing-text = The site stays as it is until everything is ready. This page follows along.
plugin-failed = { $name } { $version } couldn’t be used
plugin-why-unsigned = Nobody we or you trust has signed it, and that’s only allowed in development.
plugin-why-only-ours = This server only runs the plugins that come with Componentor.
plugin-why-package = What was kept of it is missing, or somebody has changed it.
plugin-why-folder = The site can’t write in its folder for plugins.
plugin-why-start = It couldn’t be started.
plugin-why-elements = What it brings for pages can’t be used.
plugin-why-example = It started, but it failed its own example.
plugin-why-another-copy = It works here, but not on another copy of the site.
plugin-why-interrupted = The site was stopped while it got ready.
plugin-why-gave-way = Somebody turned off or removed a plugin while this one was tried, and that goes first. Try again.
plugin-why-other = Something unexpected happened.
plugin-paused-title = Paused since { $since }
plugin-paused-row = It failed { $times } times in a row.
plugin-paused-half = It failed { $failed } of the last { $of } times.
plugin-paused-text = So the site goes on without it. Look for a new version, or let it go on if you think that it’s fixed.
plugin-trouble = It doesn’t run on this server right now
plugin-trouble-text = The site works without it meanwhile, and tries again by itself.
plugin-holds-publish = It has to be asked before anything is published. So nothing can be published until it works again, or until you turn it off.
plugin-holds-trash = It has to be asked before anything goes to the trash. So nothing can go there until it works again, or until you turn it off.
plugin-late = { $count ->
    [one] It couldn’t do one thing when it happened. The site tries again for a day.
   *[other] It couldn’t do { $count } things when they happened. The site tries again for a day.
}
plugin-says-no = The plugin “{ $plugin }” says no: { $why }
plugin-says-no-other = This also changes “{ $title }”, which is published in another language, and the plugin “{ $plugin }” says no to that: { $why }
plugin-is-needed = The plugin “{ $plugin }” keeps something about this, and is turned off. Nothing was changed. Turn it on first, or ask an administrator to do it. Drafts are saved as always.
plugin-silent = The plugin “{ $plugin }” has to be asked first, and it didn’t answer. Nothing was changed. Try again, or ask an administrator to look at it.
plugins-in-order = Who does what, and in which order
plugins-in-order-text = What one plugin has changed goes on to the next.
plugins-keys = Keys that you trust
plugins-keys-text = You have said that you trust whoever has these keys, so their plugins come without another warning.
plugin-key-since = Trusted since { $date }
plugin-key-used = Signed with it: { $plugins }
plugin-withdraw = Stop trusting it
plugin-withdraw-text = Every plugin that is signed with “{ $name }” is turned off in the same step. They keep everything, and can only be turned on again when you trust the key again.
plugin-withdraw-it = Stop trusting “{ $name }”
plugin-key-gone = Off, because you don’t trust the key “{ $name }” any more
plugin-key-gone-text = It can be turned on again when somebody has looked at it and trusts the key.
plugin-look-again = Look at it again
plugin-walls = What keeps plugins in
plugin-walls-text = If a plugin breaks out of the first of these, the next ones still stop it. How many there are depends on the server.
wall-seccomp = It can only ask the system for the few things that it needs
wall-landlock = It can’t open files or connections
wall-no-new-code = It can’t make new code while it runs
wall-sandbox = It runs in a box of the system, without files and network
wall-limits = It can only use so much memory and time
wall-missing = Not on this server.
plugin-refused-no-package = This isn’t a plugin. { $detail }
plugin-refused-too-large = It’s too large for a plugin. { $detail }
plugin-refused-manifest = Something is wrong in its plugin.json. { $detail }
plugin-refused-newer = It needs a newer version of Componentor. { $detail }
plugin-refused-signature = Its signature is wrong, so somebody may have changed it. Get it again from whoever made it.
plugin-refused-unsigned = Nobody has signed it, so there’s no telling who made it. Ask whoever made it for a signed one.
plugin-refused-only-ours = This server only runs the plugins that come with Componentor.
plugin-installed = { $name } is installed and on.
plugin-updated = { $name } is now version { $version }.
plugin-on = { $name } is on.
plugin-off = { $name } is off.
plugin-went-back = { $name } is back to version { $version }.
plugin-removed = { $name } is removed. You can bring it back for 30 days.
plugin-brought-back = { $name } is back.
plugin-resumed = { $name } goes on.
plugin-key-withdrawn = You don’t trust the key “{ $name }” any more. What was signed with it is off.
plugin-trust-first = Say that you trust whoever made it first.
plugin-without = The site runs without its plugins, so they can’t be changed now.
plugin-busy = Another change is under way. Try again in a moment.
plugin-not-now = That can’t be done now. Look at the page again.
plugin-settings = Settings
plugin-settings-of = Settings for { $name }
plugin-needs-settings = It needs its settings first
plugin-needs-settings-text = It doesn’t do anything until somebody has filled in what it needs.
plugin-remove-keeps = It has { $size } MB of its own, which is deleted with it. Take a copy first if you may need it.
plugin-copy = Get a copy
plugin-copy-text = A file with everything that the plugin has kept, without its secrets. It can have personal data in it.
plugin-space = What it has kept
plugin-space-text = { $used } of { $limit } MB. When it’s full, the plugin can’t add more, and nothing is lost.
plugin-nearly-full = { $name } has little space left
plugin-nearly-full-text = When it’s full, it can’t keep more, such as new answers or orders. Nothing that it has is lost.
plugin-give-space = Give it more space
plugin-space-limit = The most it may keep, in MB
plugin-space-wrong = Write a number of megabytes, at least 1.
plugin-tools = Tools for AI
plugin-tools-text = AI tools that people have connected to the site can use the ones that you turn on here, if the person may do the same. What the plugin answers goes to them.
plugin-tool-changes = Changes something
plugin-why-tables = Its tables can’t be made next to those that it has already.
plugin-why-types = The site has something else with the name of one of its content types, or can’t have one of its fields.
plugin-page-failed = This page can’t be shown right now
plugin-page-failed-text = The plugin that it’s from didn’t answer as it should. Open the page again in a while.
plugin-page-not-done = The plugin couldn’t do that. Nothing may have changed. Look at the page, and try again.
plugin-brings = What it adds
plugin-brings-elements = { $count ->
    [one] One element for your pages
   *[other] { $count } elements for your pages
}
plugin-brings-types = { $count ->
    [one] A content type that people here can write in, with fields of its own
   *[other] { $count } content types that people here can write in, with fields of their own
}
plugin-brings-page = A page here in the dashboard
plugin-own-words = The plugin calls it
plugin-brings-forms = It takes what visitors send in its forms
plugin-brings-call = Others can send things to { $address }
plugin-brings-call-with = Others can send things to { $address }. It sees these headers of them: { $headers }
plugin-brings-tool = A tool for AI that only reads. It’s off until you turn it on
plugin-brings-tool-that-changes = A tool for AI that changes something. It’s off until you turn it on
plugin-brings-resource = An address where programs can read something of it, for those who have the right: { $address }
plugin-brings-resource-that-changes = An address where programs can read and change something of it, for those who have the right: { $address }
plugin-brings-open = An address where everybody can read something of it, also without signing in: { $address }
plugin-brings-open-that-changes = An address where everybody can use it, also without signing in: { $address }
plugin-brings-times = Things that it does by itself, also when nobody is here: { $count }
plugin-brings-offer = Something that other plugins can take part in
plugin-brings-answer = Gets something from the plugin “{ $plugin }” and answers it
plugin-brings-telling = Tells the plugin “{ $plugin }” something
plugin-brings-hearing = Something that other plugins can tell it
plugin-brings-people = It keeps something about people, which you can find and delete
plugin-remove-used = These have something from it. It disappears there, and what you have written in it stays:
plugin-remove-used-more = and { $count } more
plugin-calls = Address for others
plugin-calls-text = Give this to the service that sends something to the plugin.
personal-data = Personal data
personal-data-text = Find what the plugins have about a person, give it to them, or delete it.
personal-data-open = Look for a person
personal-data-email = Email address
personal-data-find = Look
personal-data-found = { $count ->
    [one] The plugins have one thing about this person.
   *[other] The plugins have { $count } things about this person.
}
personal-data-none = The plugins have nothing about this person.
personal-data-user = { $name } is a user of this site
personal-data-other = Someone else
personal-data-copy = Download it
personal-data-delete = Delete it
personal-data-delete-ask = Delete everything the plugins have about { $email }?
personal-data-delete-text = It can’t be undone. Some things may have to be kept, such as receipts. Download it first if you aren’t sure.
personal-data-deleted = { $count ->
    [0] There was nothing to delete.
    [one] One thing is deleted.
   *[other] { $count } things are deleted.
}
personal-data-more = And { $count } more. All of it is in the file.
left-in-plugins = Plugins still have something about { $name }
left-in-plugins-text = { $plugins }. It isn’t deleted with the user, because some of it may have to be kept, such as receipts.
left-in-plugins-look = Look at it, or delete it
settings-saved = The settings are saved.
setting-missing = This is needed.
setting-page-none = No page
setting-page-no-pages = There are no published pages yet
setting-page-off = The page you chose before, which visitors can’t open now
setting-not-a-choice = Choose one of these.
setting-not-a-number = Write a whole number.
setting-not-valid = This can’t be used. Look for signs that don’t belong there.
setting-not-this-kind = This is another kind of key than the one that is needed here. Look at how it begins.
setting-not-a-server = Write the name of a server on the internet, such as mail.example.com.
setting-not-an-address = Write addresses that begin with https:// and are on the internet, with a space between them. At most 10.
setting-not-an-email = Write an email address, such as ann@example.com.
setting-inside = This mail server is in the server’s own network. Whoever runs the server can allow it.
setting-inside-how = How to allow it
setting-type-again = Type it again. What you typed before was for another place.
setting-given-no = It’s kept encrypted, and nobody can see it again.
setting-given-yes = You have typed it before. Leave this empty to keep it.
setting-given-before = It must be typed again, because it was for another place or another key of the site.
setting-goes-to = It’s only sent to { $places }.
setting-forget = Forget what is saved
email-test = Try it
email-test-about = Send yourself an email to see that it works.
email-test-to = Send it to
email-test-send = Send a test
email-test-subject = A test from { $site }
email-test-text = This email says that { $site } can send emails. You don’t have to do anything.
email-test-sent = The email is sent. If it doesn’t arrive, look among the unwanted ones.
email-test-not-yet = It didn’t work yet, and the site tries again by itself: { $why }
email-test-no = The email can’t be sent: { $why }
email-test-under-way = It’s still being sent. Look at this page again in a moment.
email-test-not-ready = Fill in the settings and turn the plugin on first.
email-kind-test = A test
email-kind-invitation = An invitation
email-kind-plugin = From a plugin
email-from-site = This email is from { $site }.
email-from-plugin = This email is from the plugin “{ $plugin }” on { $site }.
emails-unsent = Emails that aren’t sent
emails-unsent-text = The site tries again for three days. Then it deletes the email, and says so here for 30 days.
email-waiting = Tried { $count ->
    [one] once
   *[other] { $count } times
}. Next time: { $next }.
email-given-up = Given up. It’s from { $date }.
email-needs-a-person = Something must be changed in the settings or at the supplier.
may-read-users = See the names and email addresses of the users
may-read-published = Read what is published: { $type }
may-network = Send things to { $type }, and get answers from there
may-mail-server = Speak with a mail server that you type in its settings
may-write-entries = Read and write all of this for whoever uses the plugin, also drafts: { $type }
may-write-own-entries = Read and write what is in its own content types, also drafts, as far as whoever uses it may
may-read-secret = See a secret that you type in its settings itself, instead of only using it
may-read-visitor = See who is signed in, when they use something that the plugin has on the site
may-remember-visitors = Know a visitor again who has done something with it, such as put something in a cart. It uses a cookie, and doesn’t say who they are
may-email-people = Send emails to people whom it has in this table of its own
may-webhook = Send things to addresses that you type in its settings
may-send-email = Send emails to an address that you type in its settings
hook-the-title = Change titles where visitors see them
hook-the-excerpt = Change the short texts in lists and for search engines
hook-the-content = Change what is on the pages that visitors see
hook-document-title = Change what browsers show in the tab
hook-head-tags = Change what search engines and links to your pages say
hook-pre-publish-post = See what is about to be published, and stop it
hook-pre-trash-post = See what is about to go to the trash, and stop it
hook-save-post = Hear when something is saved
hook-publish-post = Hear when something is published
hook-unpublish-post = Hear when something is taken off the site
hook-trashed-post = Hear when something goes to the trash
hook-deleted-post = Hear when something is deleted for good
hook-send-email = Send the site’s emails, and see what is in them, also links that let people in
may-sensitive = This is about people, so be sure that you trust it.
may-new = New
may-nothing = It asks for nothing from the site. It only gets what it’s asked about.
signed-by-us = Comes with Componentor
signed-by-other = Signed with the key “{ $name }”
signed-by-nobody = Signed by nobody
review-install = Install { $name }?
review-update = Use { $name } { $version }?
review-version = Version
review-used = You have { $version } now.
review-older = This is an older version
review-older-text = You have { $version } now. Something that is mended there may still be wrong in this one.
review-like = This isn’t the { $name } that you have
review-like-text = Its name is almost the same. This one is “{ $slug }”, and yours is “{ $other }”. Only go on if you want both.
review-like-ours = This isn’t the { $name } that comes with Componentor
review-like-ours-text = Its name is the same, or almost. Ours is on the page Plugins, and needs no file.
review-made-by = Made by
review-may = What it wants to do
review-may-help = It can’t do anything else, and it can’t reach the files on the server.
review-stranger = We don’t know who made this
review-stranger-text = Componentor hasn’t looked at it. Only go on if you know where it comes from.
review-others = Somebody else made this version
review-others-text = It isn’t signed by whoever signed the { $name } that you have. Ask them if this is right before you go on.
review-fingerprint = The fingerprint of the key “{ $name }”. Whoever made it can tell you if it’s right:
review-trust = I trust whoever made this
review-if-it-fails = It’s tried first. If it doesn’t work here, the site stays as it is.
review-approve = Approve and install
review-approve-update = Approve and update

## The version, and counting installations (record 0008, Decision 17)
version = Version
version-here = This site runs Componentor { $version }.
whole-site = Your copy
whole-site-text = You can have the whole site as one file, and put it on another server or your own computer. Every Componentor can bring it back with the command “restore”. The site goes on as before.
whole-site-has = The file has everything: what isn’t published, all pictures, and everybody’s email address. So keep it as safe as a password. At another address, passkeys don’t work, and neither does signing in with a Componentor account. A password does, and the command “login” on the server gives a link to sign in with.
whole-site-download = Download the site
whole-site-takes = It’s made while you wait, which can take some minutes for a large site.
whole-site-now = Another copy is being made right now. Please try again in some minutes.
whole-site-no-room = The file needs { $needs } on the disk while it’s made, and there isn’t so much room. Delete pictures that you don’t need and empty the trash, or ask whoever takes care of the server for a copy.
whole-site-other = This site’s database has a tool of its own for copies. Whoever takes care of the server can use that, and the command “backup” for the pictures.
lost-title = Nothing on this site will last
lost-text = The site runs in a container without a volume, so everything on it is gone when the container is, such as after an upgrade. Whoever runs the server should start it with a volume at { $folder }.
newer-title = Componentor { $newest } is out
newer-text = This site has { $version }.
newer-more = See what’s new
contact = Usage data
contact-why = This tells us how many use Componentor, and how many have an old version. You’re told here when there is a newer one.
contact-allow = Share basic usage data
contact-what = Helps us improve Componentor. Never your content, or anything about your users.
contact-more = See what’s shared
contact-setup = You can change this in the settings at any time.
contact-sent = This is all that’s shared, once a day:
contact-off-for-server = This is turned off for the whole server, so nothing is sent.
contact-on = The site shares basic usage data now.
contact-off = The site shares nothing now.
report = Reporting a problem
report-text = Copy the version and what happened lately, to put in a report. It has no content, no names and no addresses.
report-copy = Copy it for a report
report-open = See what you can copy
report-title = For a report
report-about = The version, the kind of database and computer, and the last { $count } events. People, tools and entries have numbers instead of names. Read it before you share it.
report-label = Version and events

# For whoever opens the site at another address than its own.
other-address-title = This site has another address
other-address-is = On the computer that it runs on, open it here:
other-address-change = Should it work at the address that you just opened? Then set APP_URL to that address, and start the site again. APP_URL is one of the site’s settings: in its file settings.env, or in the command that starts its container.
other-address-none = There is no site at this address
other-address-typo = Look for a typo in the address.
other-address-server = Do you run this server? Then the setting APP_URL must be the address that people open. If there’s a proxy in front of the site, it must pass that address on. The site’s log says what APP_URL is now.

# Templates: the header, the footer and what else is around the content of the pages (record 0005, decision 22).
menu-templates = Templates
templates-text = A template is what many pages have in common. You make one the same way as a page, and visitors see it when you publish it.
template-header = Header
template-header-text = What is at the top of every page, usually the name of the site and its menu.
template-footer = Footer
template-footer-text = What is at the bottom of every page, usually a menu and how to reach you.
template-usual = Visitors see the one that every site has from the start.
template-usual-footer = Visitors see the menu that is chosen for the footer, or nothing.
template-make-header = Make your own header
template-make-footer = Make your own footer
template-seen = Visitors see this one.
template-waits = Visitors see it when you publish it.
template-version-in = Make it in { $language }
template-preview-note = Preview, with something from your site as an example. Only people who work on the site see this.
template-status-draft = Visitors see it when you publish it.
template-status-published = Visitors see it where it’s used.
template-status-changed = Visitors see it where it’s used, without the newest changes.
template-replaces-title = It takes the place of “{ $name }”
template-replaces-text = Visitors see “{ $name }” now. When you publish this one, they see this one instead. “{ $name }” isn’t lost: take this one off the site, and it’s back.
template-stays = Stays at the top
template-stays-help = Visitors have the header with them when they scroll down.
template-single = Around the content
template-single-text = What is around the text of each post or page: the title, the date, and more to read after it.
template-list = Newest posts
template-list-text = The list of your newest posts. It’s your front page, until you choose a page for that. Then it’s at /post.
template-not_found = Page not found
template-not_found-text = What visitors see when an address has nothing at it, usually a way on.
template-make-single = Make a template
template-make-list = Make your own list of posts
template-make-not_found = Make your own
template-make-another = Make another
template-for = For
template-for-all = Everything
template-where-all = Used on every page.
template-where-all-single = Used for everything that has no template of its own.
template-where-on = Used on: { $places }.
template-where-not = Not on: { $places }.
template-where-only-in = Only in { $places }.
template-where-not-in = Not in { $places }.
template-nowhere = Visitors don’t see this one, because its rules leave out every page.
template-instead-exact = On { $places }, they see “{ $name }” instead, because it’s made for just that.
template-instead-language = On { $places }, they see “{ $name }” instead, because it’s made for that language.
template-instead-later = On { $places }, they see “{ $name }” instead, because it was published later.
template-replaces-some-title = On { $places }, it takes the place of “{ $name }”
template-replaces-some-text = Visitors see “{ $name }” there now. It stays on the other pages.
template-still-exact-title = On { $places }, visitors still see “{ $name }”
template-still-exact-text = “{ $name }” is made for just that, so it comes before this one there.
template-still-language-title = On { $places }, visitors still see “{ $name }”
template-still-language-text = “{ $name }” is made for that language, so it comes before this one there.
template-still-later-title = On { $places }, visitors still see “{ $name }”
template-still-later-text = Both are for the same pages, and “{ $name }” was published later. To see this one there, take the other one off the site, or say where each is used.
template-no-content-title = The page’s own content isn’t in it
template-no-content-text = Visitors won’t see what is written on each page. Add “The content” where it should be.
template-table = What visitors see where
template-table-text = Of several, the one that is made for just that page comes first, then the one for that kind of page, and then the one for all of them. Of two alike, the one that was published last.
template-table-page = Page
template-table-main = Content
template-table-usual = As from the start
place-site = The whole site
place-front = Front page
place-posts = Newest posts
place-not-found = Page not found
place-entry = “{ $title }”
place-gone = A page that isn’t published
place-in = { $place }, in { $language }
template-where = Where it’s used
template-where-add = Add a place
template-where-every-language = Used in every language.
place-one = One page or post
place-left-out = not { $place }
examples-in-list = “{ $title }” isn’t published, because it still has texts that are only examples. Open it, and publish it there.

# Menus (record 0013).
menu-menus = Menus
menu-place-header = Header
menu-place-footer = Footer
menu-shows-pages = The site’s pages
menu-shows-nothing = Nothing
menu-shows-same = The same as every language
menu-every-language = Every language
menus-text = Menus are the links at the top and the bottom of your site.
menus-where = Where they show
menus-where-text = What you choose here is seen at once.
menus-waits = { $name } isn’t published yet, so visitors don’t see it here.
menus-all = All menus
menus-none = No menus yet
menus-none-text = Until you make one, the header shows the site’s pages by itself.
menu-new = New menu
menu-new-name = New menu
menu-name = Name
menu-name-help = Only you and the others who work on the site see it.
menu-from-pages = Start with the pages that the site has
menu-make = Make the menu
menu-shown-in = Shows in: { $places }
menu-shown-nowhere = Doesn’t show anywhere yet
menu-placed = Saved. Visitors see it now.
menu-placed-later = Saved. Visitors see it when the site has a published page or post.
menu-placed-waits = Saved. Visitors see it there when the menu is published.
menu-items = Items
menu-items-help = Drag an item to move it, and sideways to put it under another one. Choose it to change it.
menu-empty = Add the first item
menu-empty-text = A page, a post, the front page or an address.
menu-item-front = Front page
menu-item-address = Address
menu-item-page = Page
menu-item-post = Post
menu-item-entry = Content
menu-item-not-published = It isn’t published, so visitors don’t see it here.
menu-item-in-trash = It’s in the trash, so visitors don’t see it here.
menu-item-deleted = It’s deleted, so visitors don’t see it here.
menu-item-missing = Isn’t there in: { $languages }
menu-item-at = Number { $place } of { $of }
menu-item-at-under = Number { $place } of { $of } under { $under }
menu-move = Move { $name }
menu-step-up = Move up
menu-step-down = Move down
menu-step-in = Move in
menu-step-out = Move out
menu-remove = Remove from the menu
menu-edit = Edit
menu-edit-item = Edit { $name }
menu-edit-one = Edit an item
menu-again-back = Back to the menu
menu-open-item = Open it
menu-more-about = More about { $name }
menu-item-name = Name in the menu
menu-item-name-in = Name in { $language }
menu-item-name-help = Leave it empty to follow the title.
menu-item-follows = Follows the title
menu-item-write = Write another
menu-item-follow = Use the title:
menu-item-goes = Address
menu-add = Add to the menu
menu-add-find = Search, or write an address
menu-add-find-help = Such as example.com, an email address, tel: with a number, or /contact.
menu-add-in = In the menu
menu-add-more = There are more. Search to find them.
menu-add-found-nothing = Nothing found.
leads-list = Suggestions
leads-without-address = What has no address yet isn’t shown. It gets one when it’s published.
menu-add-address = Add the address
menu-add-here = Add
menu-add-below = Add below
menu-add-under = Add under
menu-add-one = Add
menu-add-again = Add { $name } again
menu-pick-first = First in the menu
menu-pick-last = Last in the menu
menu-pick-below = After { $name }
menu-pick-under = Under { $name }
menu-pick-other = Leads to
menu-pick-item = Choose what { $name } leads to.
menu-pick-now = Leads here now
menu-pick-change = Change
menu-pick-use = Use this address
menu-pick-done = Done
menu-added = { $name } is in the menu.
menu-removed = { $name } is removed from the menu.
menu-copied = { $name } is duplicated.
menu-leads-now = { $name } leads somewhere else now.
menu-copy = Duplicate
menu-copy-name = Copy of { $name }
menu-copy-name-more = Copy of { $name } ({ $number })
menu-copy-made = This is a copy of { $name }. It’s a draft, and shows nowhere.
menu-lands-under = Under { $name }
menu-lands-top = On the first level
menu-lands-nowhere = It doesn’t fit here: a menu has three levels
menu-item-leads = Leads to
menu-address-wrong = That address can’t be used. Write a website, an email address, a phone number that starts with tel:, or a path such as /contact.
menu-address-needs-name = Write a name too, so that visitors know where it leads.
menu-next-both = Visitors don’t see this menu yet. Choose where it shows, and then publish it.
menu-next-publish = Visitors don’t see this menu yet. Publish it when it’s ready.
menu-state-changed = Visitors see this menu without your newest changes. Publish it again when it’s ready.
menu-next-place = Visitors don’t see this menu yet. Choose where it shows.
menu-state-trash = This menu is in the trash. Restore it to change it.
menu-show-in = Show in: { $place }
menu-published-nowhere = Published.
menu-published = Published. Visitors see it now.
menu-published-later = Published. Visitors see it when the site has a published page or post.
menu-discarded = The changes are gone. The menu is as visitors see it.
menu-trashed = The menu is in the trash.
menu-restored = The menu is back.
menu-undone = Undone.
menu-deleted = The menu is deleted.
menu-discard = Discard changes
menu-rename = Rename
menu-last = Last change
menu-preview-in = Preview in { $language }
menu-preview-note = This is how the menu will look. Visitors don’t see it yet.
menu-preview-back = Back to the menu
menu-history-create = Made the menu
menu-history-change = Changed the menu
menu-history-publish = Published the menu
menu-history-discard = Discarded the changes
menu-history-trash = Moved the menu to the trash
menu-history-restore = Restored the menu
menu-did-added = { $count } added
menu-did-removed = { $count } removed
menu-did-moved = { $count } moved
menu-did-changed = { $count } changed
a-menu = Menu
menu-item-heading = Only a heading
menu-heading-text = It leads nowhere. It gathers what is under it.
menu-heading-name = Name of the heading
menu-heading-add = Add the heading
menu-heading-alone = Nothing is under it, so visitors don’t see it.
menu-heading-needs-name = Write a name: a heading has no title to follow.
menu-item-about = Short description
menu-item-about-in = Short description in { $language }
menu-item-about-help = Shows below the name in a wide panel.
menu-item-icon = Icon
menu-item-icon-only = Show only the icon
menu-item-icon-only-help = The name is still read aloud, and shows when someone points at the icon.
menu-item-picture = Picture
menu-item-picture-help = Shows in a wide panel.
menu-choose-icon = Choose an icon
menu-choose-picture = Choose a picture
menu-choose-icon-for = The icon of { $name }
menu-choose-picture-for = The picture of { $name }
menu-find-icon = Search for an icon
menu-find-picture = Search for a picture
menu-chosen-now = Chosen
menu-no-icon = No icon
menu-no-picture = No picture
menu-no-pictures-yet = There are no pictures yet.
menu-upload-in = Upload them in
menu-drop-picture = or drop one here
menu-picture-in-trash = { $name } is in the trash, so visitors don’t see it
menu-picture-gone = The picture is deleted
menu-opens = How it opens
menu-opens-help = For what you put under it. In a panel, each item under it is a column, with its own items as links.
menu-opens-as-list = As a list
menu-opens-as-panel = As a wide panel
menu-opens-panel = Wide panel
menu-new-tab = Open in a new tab
menu-seen-by = Who sees it
menu-seen-everyone = Everyone
menu-seen-signed-in = Only signed in
menu-seen-signed-out = Only signed out
menu-seen-roles = Chosen roles
menu-seen-help = What is under it is hidden with it. This hides the link. The page itself is open to whoever has its address.
menu-only-roles = Only { $roles }
menu-role-deleted = { $name } (deleted role)
menu-role-gone = A role is deleted: { $roles }
menu-role-gone-all = The role is deleted, so nobody sees it.
menu-roles-none = Choose at least one role, or let others see it.
menu-changed-now = { $name } is changed.
menu-again-theirs = Someone else has changed this too, and what they chose stays: { $what }
menu-preview-as = Seen by
menu-who-signed-out = Signed out
menu-who-signed-in = Signed in
log-menu-create = Made a menu:
log-menu-change = Changed a menu:
log-menu-publish = Published a menu:
log-menu-discard = Discarded the changes of a menu:
log-menu-trash = Moved a menu to the trash:
log-menu-restore = Restored a menu:
log-menu-delete = Deleted a menu for good:
log-menu-place = Chose the menu for:
log-refused-use-menu = Wasn’t allowed to see the menus
log-refused-change-menu = Wasn’t allowed to change a menu
log-refused-discard-menu = Wasn’t allowed to discard the changes of a menu
log-refused-publish-menu = Wasn’t allowed to publish a menu or choose where it shows
log-refused-trash-menu = Wasn’t allowed to move a menu to the trash
log-refused-restore-menu = Wasn’t allowed to restore a menu
log-refused-delete-menu = Wasn’t allowed to delete a menu
log-refused-use-design = Wasn’t allowed to see the design
log-refused-change-design = Wasn’t allowed to change the design
log-refused-write-css = Wasn’t allowed to write CSS
log-refused-change-site-css = Wasn’t allowed to change the CSS of the site
log-refused-add-font = Wasn’t allowed to add a font
log-refused-delete-font = Wasn’t allowed to delete a font

# Building a page of elements (record 0005).
build-page = Build
build-title = Title
build-title-help = It’s shown in the browser tab, in search engines and in menus. Without a title, the first heading on the page is used, and the name of the site for the front page.
build-title-part = Name
build-title-help-part = Only those who make the site see it.
build-needs-title-part = It needs a name with letters or numbers before it can be published.
build-title-hint = Give the page a title
build-canvas = The page
build-side = What the page is made of
build-add = Add
build-tree = Structure
build-search = Find something to add
build-search-none = Nothing has that name.
build-ready-made = Ready-made sections
build-add-here = Add here
build-widths = Show the page as on a
build-code = Code
build-settings = Settings
build-content = Content
build-style = Style
build-motion = Motion
build-advanced = Advanced
build-more = More about the page
build-close-sheet = Close
build-tools = Undo and redo
build-redo = Redo
build-start-title = How should the page begin?
build-start-text = Choose one, and change every word of it. More can come after it.
build-start-empty = Begin with an empty section
build-start-title-header = How should the header begin?
build-start-title-footer = How should the footer begin?
build-from = Fill in by itself
build-from-nothing = Nothing, it’s written here
build-from-this = This page
build-from-entry = The post or the page
build-from-each = Each one in the list
build-from-site = The site
build-from-fields = Fields of { $kind }
build-from-before = Before it
build-from-after = After it
build-from-otherwise = When there’s none, this is shown
build-from-otherwise-this = When there’s none, this is used
build-from-none = Nothing to show here
build-from-tiles = Fills in by itself
build-from-entry-title = Title
build-from-entry-start = Beginning of the text
build-from-entry-date = Date
build-from-entry-author = Author
build-from-entry-picture = Main picture
build-from-entry-link = Its address
build-from-site-name = Name of the site
build-from-site-home = Front page
build-from-row = The row
build-from-part-link = { $name }: its address
build-from-part-picture = { $name }: its picture
build-from-part-text = { $name }: its words
build-from-part-label = { $name }, only for a yes
build-from-part-group = { $name }: the name of the group
build-from-row-title = What it’s called
build-from-row-link = Its address
build-from-row-picture = The picture
build-from-row-kind = The kind of row
build-from-no-rows = There’s no list to show here yet. Add a field that is a list to the content type.
build-from-no-formatted = There’s no text with formatting to show here. Add such a field to the content type.
build-choose-field = Choose a field
build-with-fields = With the fields of { $kind }
build-where-one = One page or post
build-where-front = Front page
build-where-not-found = Page not found
build-where-site = Every page
build-where-language = Everything in { $name }
build-where-does = On or not on
build-where-what = Where
build-where-show = On
build-where-hide = Not on
build-where-remove = Remove this place
build-where-find = Title of the page or post
build-where-find-help = Choose one that is published.
build-where-gone = A page that isn’t published
build-where-left-out = not { $where }
build-start-title-single = How should your posts and pages look?
build-start-title-list = How should your newest posts look?
build-start-title-not_found = What should people see when a page isn’t there?
build-canvas-single = What is around the content
build-canvas-list = The newest posts
build-canvas-not_found = The page for what isn’t found
build-start-text-part = Choose one. You can change everything in it afterwards.
build-title-hint-part = Give it a name
build-about-part = About this template
build-canvas-header = The header, with the front page as an example under it
build-canvas-footer = The footer, with the front page as an example over it
build-nothing-chosen = Press something on the page to change it, or drag something new onto it.
build-needs-script = Building a page needs JavaScript. You can read the page and see its history without it.
build-tree-empty = The page is empty so far.
build-out = Choose what it’s in
build-up = Move up
build-down = Move down
build-copy = Make a copy
build-remove = Delete
build-bold = Bold
build-italic = Italic
build-link = Link
build-move = Move
build-unknown = Unknown
build-unknown-help = This element comes from something that isn’t on this site now. It stays as it is.
build-plugin-off = This comes from the plugin “{ $plugin }”, which is turned off. Visitors see what it showed last if that’s still right, or only what you have written in it.
build-text-tools = The text
build-add-before = Add before
build-add-after = Add after
build-hint-heading = Heading
build-hint-paragraph = Write something
build-hint-list-item = A point
build-hint-button = What happens when it’s pressed
build-hint-link = Where it goes
build-none = None
build-as-it-is = As it is
build-play = Play
build-motion-none = No motion
build-motion-usual = As usual
build-motion-help = Visitors who have asked their device for less motion see the page without it. What is on the screen when the page opens is there at once.
build-motion-still = Your device is set to less motion, so nothing moves here. Visitors who haven’t chosen that see the motion.
build-own-value = Your own
build-look-more = More
build-choose-picture = Choose a picture
build-film-send = Send a video
build-film-choose = Choose from the library
build-film-none = That picture has no video. Send the video here, and it gets one.
build-film-on-its-way = The video is on its way. You can go on meanwhile.
build-film-not-there = “{ $name }” isn’t on the page
build-film-unplayable = This browser can’t play the video, so others can’t either. Save it as MP4 with H.264, and try again.
build-fill-linear = From one color to another
build-fill-glow = A soft glow
build-fill-plain = One color
build-fill-none = None
build-fill-own = Your own, in several layers
build-fill-nothing = Nothing
build-fill-parts = Colors
build-fill-one = Color
build-fill-other = Second color
build-fill-part = Percent
build-fill-way = Direction
build-fill-angle = Direction in degrees
build-fill-at = Where
build-fill-at-0 = At the top
build-fill-at-1 = At the top, to the left
build-fill-at-2 = At the top, to the right
build-fill-at-3 = In the middle
build-fill-at-4 = At the bottom, to the left
build-fill-at-5 = At the bottom
build-fill-at-6 = At the bottom, to the right
build-fill-size = Size
build-fill-size-0 = Small
build-fill-size-1 = Medium
build-fill-size-2 = Large
build-fill-own-help = The layers, with the one on top first
build-design-add = Add
build-design-add-color = A color of your own
build-design-add-color-such = Such as: brand
build-design-add-radius = A corner of your own
build-design-add-radius-such = Such as: huge
build-take-away = Take this away
build-looks-on = Choices here are for
build-from-width = Comes from { $width }
build-is-in = What it’s in
build-find-icon = Search for an icon
build-other-picture = Choose another picture
build-picture-on-its-way = Your picture is on its way. It’s here in a moment.
build-picture-lost = The connection was lost before the whole picture was here. Try again.
build-lacks-name = It has no words yet. People who listen to the page can’t hear where it goes.
build-lacks-description = Say in a few words what it shows, for people who can’t see it.
build-missing-one = One thing lacks a few words
build-missing-many = { $count } things lack a few words
build-missing-text = Some people listen to a page, or can’t see its pictures. A few words from you help them. You can publish now and add them later too.
build-lacks-words = This is an example. Write what is true for your site.
build-examples-one = One text is still an example
build-examples-many = { $count } texts are still examples
build-examples-text = They came with the design, and nobody has changed them. Visitors read them as yours.
build-examples-write = Write my own
build-examples-right = It’s right
build-examples-kept = It’s no longer an example
build-examples-none = Everything is yours now
build-give-name = Give it a name
build-describe = Describe it
build-line = Line { $line }:
build-code-text = The page as code
build-code-only = Only what is chosen
build-code-help = The page follows what you write as soon as it can be read. Ctrl and space shows what can come next.
build-code-choices = What can come next
build-code-kept = The page stays as it was until this is right.
build-link-title = Where should it go?
build-link-help = An address on this site, such as /about, or anywhere else.
build-link-remove = No link
build-video-title = Which video?
build-video-help = The address of the video at YouTube or Vimeo.
build-address = Address
build-address-wrong = This doesn’t work as an address here.
build-use = Use it
build-not-possible = That isn’t possible here.
build-not-moved = Nothing was moved.
build-moved = Moved: { $name }
build-added = Added: { $name }
build-removed = Deleted: { $name }
build-copied = Copied
build-undone = Undone
build-redone = Done again
build-undo-clashed = Somebody else has changed the same thing since, so it can’t be undone.
build-is-first = It’s the first one already.
build-is-last = It’s the last one already.
build-paste-wrong = This can’t be read as a part of a page.
build-published = It’s published. Everybody can see it now.
build-publish-again = Somebody has just changed the page. Look at it once more, and publish then.
build-publish-failed = Something went wrong on the site, so it isn’t published. Try again in a while.
build-publish-offline = The site doesn’t answer, so it isn’t published. Try again when you’re connected.
build-publish-wait = You have done a lot in a short time, so it isn’t published yet. Wait a few minutes, and try again.
build-publish-says-no = The plugin “{ $plugin }” says no: { $why }
build-publish-silent = The plugin “{ $plugin }” has to be asked first, and it didn’t answer. Nothing was published.
build-all-screens = All screens
build-looks-on-base = What you choose here is for every screen.
build-looks-on-tablet = What you choose here is for tablets and phones only.
build-looks-on-phone = What you choose here is for phones only.
build-has-its-own = { $width } has its own
build-not-all-saved = Not all of it is saved
build-waiting-show = Show it
build-waiting-let-go = Leave it out
build-waiting-words = The words that aren’t on the page
build-copy-words = Copy the words
build-put-back = Put it back
build-not-put-back = There’s no room for it on the page now. It’s kept here.
build-put-elsewhere = Somebody else has changed the page, so something you did isn’t exactly where you put it. Nothing is lost.
build-field-wrong = “{ $field }” isn’t right yet
build-field-wrong-text = You wrote “{ $typed }” for { $name }. That can’t be used, so the page is as it was before.
build-words-held = Your last words aren’t saved
build-words-too-long = The text has { $count } characters, and one element takes { $most }. Make it shorter, or move a part of it to another element.
build-words-not-possible = The page can’t take this text as it is. It stays where you wrote it until it’s changed.
build-left-out = It’s left out
build-understood = OK
build-words-removed = You deleted what they were in. Put them back when you like.
build-code-brought = More code that isn’t finished
build-code-brought-text = You wrote it in another window. Go on with it here, and the code that you have open waits instead.
build-code-go-on = Go on with it
build-taken-title = Somebody deleted what you were working on
build-taken-text = Your words are here. Go on writing, and put them back when you like.
build-taken-element = It isn’t on the page any more. You can put it back as you had made it.
build-code-held = Your code isn’t on the page yet
build-code-held-text = Something in it isn’t finished. It’s kept as you wrote it, and the page is as it was before.
build-words-brought = These words aren’t on the page
build-words-brought-text = You wrote them here the last time, and they were never saved.
build-pasted-title = What you pasted isn’t on the page
build-pasted-text = The page has no room for all of it. Here it is, so that you can use a part.
build-picture-in-library = What the picture was for isn’t on the page any more. You find the picture in the media library.
build-picture-not-there = { $name } isn’t on the page
build-sign-in-again = Sign in again
build-signed-out-here = You’re signed out. Sign in in a new tab, and this page goes on by itself. What you’ve done is kept in this browser.
build-overwritten-choice = You both changed the same thing
build-overwritten-choice-text = Your choice counts. { $name } had chosen this:
build-overwritten-choice-own = You changed the same thing in two windows
build-overwritten-choice-own-text = What you chose in this window counts. In the other one you had chosen this:
build-value-empty = Nothing
build-value-yes = Yes
build-value-no = No
build-not-with = Something won’t be published
build-not-with-text = This isn’t on the page yet. You can publish without it now. It’s kept here meanwhile.
build-lifted = Lifted: { $name }. The arrows carry it, Enter lets it go, and Escape leaves it where it was.
build-lands-before = Before { $name }
build-lands-in = At the end of { $name }
build-choose-first = Choose the element itself first, with a click or Escape. Then this key deletes it.
build-color-page = The page
build-color-surface = Surface
build-color-text = Text
build-color-soft = Soft text
build-color-faint = Faint text
build-color-rule = Thin line
build-color-line = Line
build-color-accent = Accent
build-color-on-accent = On the accent
build-color-focus = Focus
build-token-font-text = As the text
build-token-font-heading = As the headings
build-token-shadow-s = Small
build-token-shadow-m = Medium
build-token-shadow-l = Large
build-rename = Rename
build-name-of = Name of: { $name }
build-hide = Hide
build-show = Show
build-hidden = Hidden
build-hidden-on = Hidden on: { $where }.
build-hidden-help = Hidden on every screen. Visitors don’t see it.
build-now-hidden = Hidden: { $name }
build-now-shown = Shown again: { $name }
build-named = Named style
build-named-none = None
build-named-nothing = Give a look you like a name, and use it on every page. Change it once, and all of them follow.
build-named-nothing-here = The site has no named styles for this yet.
build-named-update = Update “{ $name }” with this
build-named-make = Make a new one
build-named-rename = Rename
build-named-delete = Delete
build-named-make-title = What should this look be called?
build-named-make-text = It’s made from how this one looks now, and can be chosen for this kind of element on every page: { $kind }.
build-named-make-yes = Make it
build-named-made = “{ $name }” is ready to use on every page.
build-named-update-title = Change “{ $name }” everywhere?
build-named-update-text = Everything that has this style gets the new look at once, on published pages too.
build-named-update-yes = Change it everywhere
build-named-updated = “{ $name }” is changed on every page.
build-named-rename-title = What should the style be called now?
build-named-rename-yes = Rename
build-named-delete-title = Delete “{ $name }”?
build-named-delete-text = Everything that has this style looks as it does without it, on published pages too.
build-named-deleted = “{ $name }” is deleted.
build-look-copy = Copy the look
build-look-paste = Use the look you copied
build-look-pasted = It has the look you copied.
build-look-nothing = Copy an element first. Then its look can be used here.
build-design = Design
build-design-help = Colors, letters and room for the whole site. Try them out here. Visitors see nothing before you save.
build-design-change = Change the design of the site
build-design-held = You’re trying out another design
build-design-held-text = Only you see it. When you save it, it’s on every page at once, published pages too.
build-design-save = Save for the whole site
build-design-let-go = Back to how it was
build-design-saved = The whole site has the new design.
build-design-clash = Somebody else has just changed the same thing. Look at it once more, and save then.
build-design-failed = The design couldn’t be saved right now. Try again.
build-design-wrong = You wrote “{ $typed }”. That can’t be used here, so it’s as it was before.
build-design-as-from-start = As it was from the start
build-design-hard-on-light = { $words } on { $on } can be hard to read on light pages. More contrast helps.
build-design-hard-on-dark = { $words } on { $on } can be hard to read on dark pages. More contrast helps.
build-design-color = Colors
build-design-font = Letters
build-design-size = Sizes of text
build-design-space = Room
build-design-radius = Corners
build-design-shadow = Shadows
build-design-width = Width of the content
build-design-motion = Motion
build-design-pages = Between pages
build-design-pages-help = What visitors see when they go from one page to another. A browser that can’t show it just opens the page.
build-design-pages-none = Nothing
build-design-pages-fade = One page fades into the next
build-design-pages-grow = The picture grows into the next page
build-design-speed = How fast
build-design-speed-help = In thousandths of a second, up to 1500.
build-design-delay = How long it waits first
build-design-delay-help = In thousandths of a second, up to 1000.
build-design-strength-help = 100 is as much as usual, and 0 is nothing. Up to 300.
build-design-light = On light pages
build-design-dark = On dark pages
build-design-short-light = Light
build-design-short-dark = Dark
build-design-from = Smallest
build-design-to = Largest
build-design-down = Down
build-design-blur = Blur
build-design-strength = Strength
build-design-of-text = Text
build-design-of-heading = Headings
build-design-font-sans = Clean
build-design-font-serif = Classic, with serifs
build-design-font-system = As on the visitor’s device
build-design-font-mono = All letters equally wide
build-turn-round = Show from right to left
build-show-on = Show the page as on: { $width }
build-find = Add, find or do something
build-find-do = Do
build-find-here = On this page
build-find-pages = Other pages
build-find-no-title = No title
build-write = Write in it
build-paste = Paste
build-keys-page = On the page
build-keys-text = While you write
build-keys-choose = Choose another element
build-keys-move = Move it up or down
build-keys-in-out = Move it out or in
build-keys-out = Choose what it’s in
build-keys-find = Add, find or do something
build-keys-save = Save now
build-keys-done = Stop writing
build-changed-by-ai = An AI tool has changed this
build-kind = Kind of text
build-kind-text = Text
build-kind-heading = Heading
build-kind-list = List
build-kind-numbers = Numbered list
build-kind-quote = Quote
build-kind-is = It’s now: { $name }
build-point-in = Move in
build-point-out = Move out
build-pictures-left-out = Pictures on other websites were left out. Upload them, or choose them in the media library.
build-code-called = Its name
build-code-named = A named style of the site
build-code-motion = How it moves
build-question-name = Name
build-design-screen = Screens
build-design-screen-help = How wide a window is, in pixels, that counts as a tablet or a phone. All pages, menus and pictures change there, and so do the widths here in the builder.
build-token-screen-tablet = Tablet below
build-token-screen-phone = Phone below
build-token-pages-change = When the page changes
build-token-strength-little = A little
build-token-strength-medium = Medium
build-token-strength-much = A lot
build-token-speed-quick = Quick
build-token-speed-calm = Calm
build-token-speed-slow = Slow
build-token-delay-none = Not at all
build-token-delay-short = A moment
build-token-delay-long = A little longer
build-token-width-text = Text
build-token-width-wide = Wide
build-token-radius-s = Small
build-token-radius-m = Medium
build-token-radius-l = Large
build-token-radius-full = Round

# CSS and fonts
build-line-character = Line { $line }, character { $character }:
build-css-for = What the CSS is for
build-css-for-element-short = What is chosen
build-css-for-page-short = This page
build-css-for-site-short = The whole site
build-css-for-element = For { $name } and what is in it, and nothing else on the page. & is the element itself.
build-css-for-page = For this page only. It’s published together with the page.
build-css-for-site = For every page. Only you see it until you save it for the whole site.
build-css-help = You see it as you write. Ctrl and space shows what can come next, such as the colors and fonts of the site.
build-css-kept = It looks as it did before until this is right. What you wrote is kept.
build-css-picture = Put in a picture
build-css-close = Close the CSS
build-css-element = Write CSS for this element
build-css-element-change = Change the CSS of this element
build-css-page = Write CSS for this page
build-css-page-help = For what the choices here can’t do. It’s only for this page.
build-css-site = Write CSS for the whole site
build-css-site-help = For what the choices here can’t do. It’s for every page.
build-css-held = Your CSS isn’t in use yet
build-css-held-element = Something in what you wrote for an element isn’t finished. It’s kept as you wrote it.
build-css-held-page = Something in what you wrote for this page isn’t finished. It’s kept as you wrote it.
build-css-held-site = Something in what you wrote for the whole site isn’t finished. It’s kept as you wrote it.
build-css-taken = The element you wrote CSS for is gone
build-css-taken-text = Here is what you wrote. Copy it if you want to use it somewhere else.
build-css-brought = CSS that isn’t finished
build-css-brought-text = It has no place here now. Copy it if you want to use it.
build-css-left-out = The CSS in what you copied was left out. Only administrators can write CSS here.
build-class = Your own names for it
build-class-help = So that CSS can find it, such as: card wide. In the CSS you write .card.
build-code-class = Names of your own, for CSS
build-code-css = CSS for this element
build-fonts = Your own fonts
build-fonts-add = Add fonts
build-fonts-right = WOFF2, WOFF, TTF or OTF. Make sure you have the right to use the font on a website.
build-fonts-came = Here now: { $names }. Choose it above, for headings or text.
build-font-on-its-way = { $name } is on its way.
build-font-failed = That didn’t work right now. Try again.
build-font-italic = italic
build-font-delete = Delete { $name }
build-font-delete-yes = Delete the font
build-font-deleted = { $name } is deleted.
build-font-is-free = Nothing on the site uses it.
build-font-is-used = It’s used here: { $places }. Those places get the font that the site had from the start.
build-font-in-css = the CSS of the site
build-font-in-style = the style “{ $name }”
build-font-in-more = { $count } more
css-of-site = The CSS of the whole site
font-not-one = This isn’t a font that a website can use. Choose a WOFF2, WOFF, TTF or OTF file.
font-collection = This file has several fonts in it. Add each of them as a file of its own.
font-old = This font is of an old kind that browsers no longer show. Look for it as WOFF2, TTF or OTF.
font-broken = Something in this file is damaged, so browsers couldn’t show it. Get the file once more from where you found it.
font-empty = There are no letters in this file.
font-too-large = A font can be at most 10 MB. As WOFF2 it’s much smaller.

# Icon sets
icons = Icons
icons-text = The icons that you can choose from for your menus and pages. You can add your own sets, as SVG files or as one ZIP file.
icons-ours = Built-in icons
icons-ours-text = Every site has these.
icons-mine = My icons
icons-count = { $count ->
    [one] One icon
   *[other] { $count } icons
}
icons-sets = Your sets
icons-none = No icons of your own yet
icons-none-text = Drop SVG files or a ZIP file here, or choose them.
icons-add = Add icons
icons-add-here = Add icons to this set
icons-files = SVG files or a ZIP file
icons-files-help = A ZIP file becomes a set with the same name. Icons are called what their files are called. One color follows the text around it, and several stay as they are.
icons-files-help-set = Icons are called what their files are called. One with the same name as an icon here takes its place, also where it’s shown.
icons-drop = Drop SVG files or a ZIP file anywhere in this window.
icons-reading = Reading the icons…
icons-find = Search in this set
icons-find-first = There are more. Search to find the others.
icons-empty = This set has no icons.
icons-name = Name of the set
icons-name-text = Give the set another name
icons-delete-set = Delete the set
icons-delete-one = Delete { $name }
icons-delete-title = Delete “{ $name }”?
icons-delete-set-text = { $count ->
    [0] The set is deleted for good.
    [one] The set and its icon are deleted for good.
   *[other] The set and its { $count } icons are deleted for good.
}
icons-delete-text = The icon is deleted for good.
icons-used = It’s used here:
icons-used-text = Those places show only the words beside the icon afterwards. Nothing else changes.
icons-used-now = Somebody has begun to use it. Look at where it’s used first.
icons-deleted = “{ $name }” is deleted.
icons-renamed = The set is now called “{ $name }”.
icons-new = { $count ->
    [one] One new icon is in “{ $set }”.
   *[other] { $count } new icons are in “{ $set }”.
}
icons-changed = { $count ->
    [one] One icon in “{ $set }” is replaced by the new one.
   *[other] { $count } icons in “{ $set }” are replaced by the new ones.
}
icons-same = { $count ->
    [one] One icon was in “{ $set }” already.
   *[other] { $count } icons were in “{ $set }” already.
}
icons-too-much = That’s too much at once. Send at most { $files } files and { $most } MB, in several rounds if you have more.
icons-and-more = and { $count } more
icons-out-not-an-svg = Left out because they aren’t SVG files that can be read: { $names }.
icons-out-unsafe = Left out because they have a script, a link or something else that isn’t safe: { $names }.
icons-out-picture = Left out because they have a photo or another picture inside: { $names }.
icons-out-text = Left out because they have text in them. Make the letters into shapes first: { $names }.
icons-out-unknown = Left out because they have an effect or a pattern that icons can’t have: { $names }.
icons-out-too-much = Left out because they are too large or too detailed for icons: { $names }.
icons-out-empty = Left out because there’s nothing to see in them: { $names }.
icons-out-other-file = Left out because only SVG files can be icons: { $names }.
icons-out-broken-zip = This ZIP file can’t be read. Make it again, or send the SVG files themselves: { $names }.
icons-out-too-many = Left out because it was too many at once. Send these in another round: { $names }.
icons-out-same-name = Left out because another file has the same name: { $names }.
icons-out-is-there = Left out because the set has other icons with these names: { $names }.
icons-out-no-room = Left out because the set is full: { $names }.
menu-icons-ours = Built-in
menu-icons-import = Import icons
menu-icons-drop = or drop SVG files or a ZIP file here
menu-icons-manage = All icon sets
menu-icon-gone = The icon is deleted
log-icon-create = Made an icon set:
log-icon-add = Added icons to a set:
log-icon-rename = Gave an icon set another name:
log-icon-delete = Deleted icons for good:
log-refused-use-icon = Wasn’t allowed to see the icon sets
log-refused-add-icon = Wasn’t allowed to add icons
log-refused-change-icon = Wasn’t allowed to change an icon set
log-refused-delete-icon = Wasn’t allowed to delete icons

## The front page (record 0017)
front-page-text = What visitors get when they open the address of your site.
front-page-shows = The front page shows
front-page-newest = The newest posts
front-page-newest-help = It changes by itself when you publish a post.
front-page-a-page = A page
front-page-a-page-help = A page that you have built. The newest posts then have an address of their own.
front-page-no-pages = Make a page first. Then you can choose it here.
front-page-which = Choose a page
front-page-choose = Choose which page it should be.
front-page-off = not published
front-page-now = What visitors see now
front-page-posts-at = The newest posts:
front-page-not-in = The page isn’t published in this language.
front-page-is = This is the front page
front-page-address-help = The front page has the address of the site, so there’s nothing to write here.
front-page-waits = The front page isn’t published
front-page-waits-help = Visitors see the newest posts until this page is published.
front-page-use = Use as the front page
front-page-use-help = Visitors then see this page at { $address }.
front-page-use-draft-help = You can choose it already. Visitors see it at { $address } when it’s published.
front-page-posts = Show the newest posts instead
front-page-delete = “{ $title }” is chosen as the front page. If you delete it, the front page keeps showing the newest posts.
front-offer-title = Should “{ $title }” be the front page?
front-offer-text = Now visitors see the newest posts at { $address }.
front-offer-keep = Keep the newest posts
front-ask-unpublish = Take the front page off the site?
front-ask-trash = Move the front page to the trash?
front-ask-front-page = Change the front page?
front-ask-until = “{ $title }” is the front page. Visitors will see the newest posts at { $address } until “{ $new }” is published there.
front-ask-text = “{ $title }” is the front page. Visitors will see the newest posts at { $address } instead.
front-ask-again = If you publish it again, it’s the front page again.
one-front-page = This is the front page now.
one-front-waits = This will be the front page when it’s published.
one-front-posts = The front page shows the newest posts now.
log-change-front-page = Changed what the front page shows
log-refused-use-front-page = Wasn’t allowed to see what the front page shows
log-refused-change-front-page = Wasn’t allowed to choose the front page

## Content types: what people can write, and the form that each has (record 0015)
menu-types = Content types
types-text = What people can write on your site, and the form that they fill in for each.
types-own = Your own
types-none = Is there something else to write about?
types-none-text = Make a content type for what your site has many of, such as recipes, trips or people who work with you.
types-every-site = On every site
types-every-site-text = You can add fields to these too.
type-new = New content type
type-ask-name = What do you call them?
type-ask-name-help = The name for many of them, such as Recipes or Trips.
type-make = Make it
type-needs-script = This page needs JavaScript. Turn it on in your browser.
type-no-name = No name yet
type-kinds = Fields
type-kinds-help = Drag one into the form, or press it.
type-which = What should be filled in here?
type-form = The form
type-its-text = Text
type-every-has = Every one has a title and a text. Your fields come after them.
type-empty = Add the first field
type-empty-list = Put fields here
type-add-field = Add a field
type-add-kind = Add a kind of row
type-new-kind = New kind
type-add-above = Add above
type-add-below = Add below
type-add-above-of = Add a field above { $name }
type-add-below-of = Add a field below { $name }
type-open-field = Change { $name } ({ $kind })
type-kind-of-row = Kind of row
type-required-mark = Required
type-when = Only when { $field } is { $answers }
type-take-away = Take away
type-at = { $place } of { $of }
type-at-in = { $place } of { $of } in { $in }
type-moved = { $name }: { $where }
type-lands-first = First
type-lands-after = After { $name }
type-lands-in = In { $name }: { $where }
type-lands-outside = Drag it into the form
type-lands-deep = There are too many levels here
type-removed = { $name } is taken away.
type-removed-live = { $name } is out of the draft. Visitors see it until you publish, and what is written in it is kept.
type-someone-removed = Somebody took this field away.
type-field-gone = This field is gone
type-field-gone-text = It was taken away. The history says by whom, and can bring it back.
type-not-saved = That wasn’t saved, because the site didn’t answer.
type-overwrote = Somebody else had just written “{ $was }” there. Yours is there now.
type-overwrote-something = Somebody else had just changed that. Yours is there now.
type-name-wrong = That name can’t be used. Use lowercase letters, digits and underscores, begin with a letter, and choose one that nothing else here has or had.

## The settings of a field
type-choose-one = Press a field in the form to change it.
type-set-name = Name
type-set-help = Help
type-set-help-help = A few words below the field that say what to write.
type-set-required = Must be filled in
type-set-required-help = Nobody can publish without it.
type-more = More
type-set-kind = Kind of field
type-choices = Choices
type-choice = Choice
type-choice-add = Add a choice
type-choice-remove = Take away { $name }
type-choices-help = You can paste a list, with one on each line.
type-only = What can be chosen
type-only-help = Without any marked, all of them can.
type-several = Several can be chosen
type-longest = The most characters
type-least = Smallest
type-largest = Largest
type-whole = Only whole numbers
type-fewest-rows = Fewest rows
type-most-rows = Most rows
type-most = The most that can be chosen
type-add-label = What the button says
type-add-label-help = The button that adds a row, such as “Add a stop”.
type-default = Filled in from the start
type-default-help = New ones begin with this.
type-default-yes = On from the start
type-default-none = Nothing
type-show = Show it
type-show-always = Always
type-same = The same in every language
type-same-help = For what isn’t translated, such as a price or a date.
type-main-picture = Use as the main picture
type-main-picture-help = It’s then shown in lists and when somebody shares the page.
type-is-main-picture = This is the main picture. It’s shown in lists and when somebody shares the page.
type-code-name = Name in code
type-code-name-help = For designs and other programs. It follows the name until you write another.
type-code-name-live = For designs and other programs. It stays, because what people have written is kept under it.
type-hierarchical = One can be under another
type-hierarchical-help = For what has parts, such as countries with cities.
type-only-inside = Only shown inside other pages
type-only-inside-help = They get no address of their own. For what belongs in lists, such as opening hours or logos.
type-on-site = On the site
type-site-no-design = Visitors see the title and the text of each one now. Make a design, and they see your fields too.
type-site-has-design = Each one is shown with this design. A field that you add later isn’t in it until you put it there.
type-site-inside = They have no pages of their own. Visitors see them where a page lists them.
type-site-change = Change the design “{ $name }”
type-site-design = Make a design with the fields
type-site-list = Make a page that lists them
type-site-listed = Open the page that lists them
# The address of that page, such as all-trips. What the type itself is called is where each of them is.
type-list-address = all { $name }
type-address = Their addresses begin with
type-from-plugins = From plugins
type-taken-away = Taken away
type-taken-away-help = What people wrote in these is kept, and is there again if you bring them back.
type-bring-back = Bring back
type-lacks-label = It needs a name.
type-lacks-fields = It needs a field in it.
type-lacks-kinds = It needs a kind of row.
type-lacks-choices = It needs choices.

## Publishing a content type, and the rest that is done to it
type-write-one = Write one
type-see-entries = See what is written
type-not-ready = Not ready to publish yet
type-publish-loses = Something goes from what is already written
type-publish-loses-text = Nothing is deleted. It’s kept, but nobody sees it unless you bring the field back.
type-loses-field = { $more ->
    [yes] Written in { $count } of them or more
   *[no] { $count ->
        [one] Written in 1 of them
       *[other] Written in { $count } of them
    }
}
type-loses-moved = { $more ->
    [yes] Written in { $count } of them or more. What is written doesn’t move along
   *[no] { $count ->
        [one] Written in 1 of them. What is written doesn’t move along
       *[other] Written in { $count } of them. What is written doesn’t move along
    }
}
type-loses-choice = { $more ->
    [yes] Chosen in { $count } of them or more
   *[no] { $count ->
        [one] Chosen in 1 of them
       *[other] Chosen in { $count } of them
    }
}
type-published = Published. The form is as you made it.
type-published-now = { $name } is published. The form is ready to be filled in.
type-discard-ask = Throw away the draft?
type-discard-text = The form goes back to what is published. You can undo this in the history.
type-discarded = The draft is gone. The form is as it’s published.
type-delete-text = Only a content type that nothing is written in can be deleted. Its form is gone for good.
type-deleted = The content type is deleted.
type-has-entries = Something is written in it, also in the trash perhaps. Delete that first.
type-undone = Undone. The change is in the draft.
type-did-added = added { $fields }
type-did-removed = took away { $fields }
type-did-changed = changed { $fields }
type-did-moved = moved { $fields }
type-did-set-label = gave the type another name
type-did-set-hierarchical = changed whether one can be under another
type-did-set-only-inside = changed whether they have pages of their own
history-create-type = Made it
history-change-type = Changed the draft
history-discard-type = Threw away the draft
history-publish-type = Published

## What a field can be
kinds-write = To write
kinds-choose = To choose
kinds-media = Pictures
kinds-point = From your site
kinds-hold = To put fields together
color-pick = choose a color
color-wrong = Press the square to choose a color, or write one like #c0392b.
kind-text = Short text
kind-text-help = One line, such as a name
kind-lines = Long text
kind-lines-help = Several lines, without formatting
kind-rich = Formatted text
kind-rich-help = With headings, lists and links
kind-number = Number
kind-number-help = Such as a price or a distance
kind-date = Date
kind-moment = Date and time
kind-link = Link
kind-link-help = An address and its words
kind-color = Color
kind-one = One of several
kind-one-help = A list where one is chosen
kind-several = Some of several
kind-several-help = Boxes to mark
kind-yes = Yes or no
kind-image = Picture
kind-gallery = Pictures
kind-file = File
kind-file-help = One from the library
kind-entries = Posts and pages
kind-entries-help = Or others that you have made
kind-people = People
kind-people-help = Who have an account here
kind-terms = Categories and tags
kind-list = List
kind-list-help = Rows with the same fields, such as the days of a trip
kind-group = Group
kind-group-help = Fields that belong together
kind-mixed = Mixed list
kind-mixed-help = Rows of different kinds

# What the site says to search engines (record 0016).
search-engines = Search engines
search-engines-text = Search engines and AI tools find your pages by themselves. Here you say what the site is about.
search-about = What the site is about
search-about-in = What the site is about, in { $language }
search-about-help = A sentence or two. They are shown with the front page in search engines, and where somebody shares a link to it.
search-hide-site = Keep the whole site out of search engines
search-hide-site-help = For a site that isn’t ready. People with the address still see it. Search engines may need some days before they notice a change.
search-looks = How it can look
search-looks-help = Search engines decide themselves what they show.
search-no-text = No description yet.
search-lists = What programs read
search-lists-text = These follow what you publish. There’s nothing to set up.
search-sitemap = Every address, for search engines
search-llms = What the site is and what is on it, for AI tools
search-robots = Where programs may go
search-site-hidden-title = The site is kept out of search engines
search-site-hidden-text = Every page asks search engines to leave it out.
search-title = Title in search engines
search-title-help = Only if it should be another than the title of the page.
search-description = Description in search engines
search-description-help = What the page is about, in a sentence or two. Otherwise the start of the text is used.
search-picture = Picture when it’s shared
search-picture-help = Otherwise the main picture is used.
search-hidden = Keep this out of search engines
search-hidden-help = Visitors still see it, and links to it work.
search-is-hidden = Search engines are asked to leave this out.
log-change-search-engines = Changed what search engines are told
log-refused-use-search-engines = Wasn’t allowed to see what search engines are told
log-refused-change-search-engines = Wasn’t allowed to change what search engines are told
