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
menu-settings = Settings
your-account = Your account
your-profile = Your profile
your-look = Language and colors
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
site-more-under = More under { $name }
site-footer-menu = Footer menu
site-home = Home
site-more = More posts
site-older = Older posts
site-newest = Newest posts
site-no-posts = Nothing here yet.
site-missing-title = Nothing here
site-missing-text = This address has no page. It may have moved, or the address may have a typo.
site-to-front = Go to the front page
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
not-possible = That can’t be done now. If it’s about publishing, it may need a title, or the page above it isn’t published.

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
see-history = See the history
view-page = See it on the site
restored-text = What you wrote last time in this browser hadn’t been saved. It’s back, and is being saved now.
restored-more = More that you wrote is still kept in this browser. It comes back when the site can be reached and has saved this.
too-long = This is too much for one page. Shorten it to save the rest.
too-much-text = You have saved a lot in a short time. What you write is kept in this browser, and saved as soon as the site takes more.
cant-edit-this = This part can’t be edited here yet. It stays as it is.
moved-up = Moved up
moved-down = Moved down
publish-changes = Publish changes
undone-step = Undone
redone-step = Done again
status-help-draft = Only people who work on the site see it.
status-help-published = Visitors see it.
status-help-changed = Visitors see it without the newest changes.
status-help-trash = Restore it to change it.
status-help-other = Visitors don’t see it.
by-author = Written by { $name }
published-on = Published
address-help = It’s made from the title when you publish, if you leave it empty.
address-change-help = If you change it, the old address stops working when you publish.
later-fields = Can’t be filled in here yet: { $names }
choose = Choose
link-address = Address
link-words = Text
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
link-hint = https:// or /about
link-remove = Remove the link
link-wrong = Write a web address, an email address, or an address on this site that starts with /.
done = Done
keys = Keyboard shortcuts
keys-leave = Tab goes on to the next field.
key-new = New paragraph
key-line = New line in the same paragraph
preview-note = Preview. Only people who work on the site see this.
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
right-upload = Upload pictures
right-upload-help = Into the library. They are marked as put there by AI, and you can remove them.
right-upload-off = Your role can’t upload pictures.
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
right-upload-short = uploads pictures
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

## Connecting an AI tool
join-title = Connect an AI tool?
join-text = It wants to work with this site as you ({ $email }).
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
log-refused-users = Wasn’t allowed to change users
log-refused-settings = Wasn’t allowed to change the settings
log-refused-connections = Wasn’t allowed to end someone else’s connection
log-refused-other = Wasn’t allowed to do something

# Uploading pictures. `upload-broken` and those after it are also in the answers of the API.
upload-broken = The connection was lost before the whole file was here. Try again when you have a better one.
upload-not-fetched = We couldn’t find a picture at this address. It works when the address is public, starts with https:// and leads straight to a picture. You can also send the file itself.
upload-no-place = You already have many pictures on their way. This one can go as soon as one of them is done.
upload-disk-full = The server’s disk is almost full, so there’s no room for this picture right now. Try again in ten minutes. If it’s still full then, whoever takes care of the server can make room.
upload-paused = Two of your pictures took longer than we can wait, so uploading takes a break. You can go on in { $minutes ->
    [one] a minute
   *[other] { $minutes } minutes
}. Saving those two again in a picture program usually helps.
upload-no-room = The library is full. Delete pictures that you don’t need and empty the trash, and there’s room again.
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
update-setup = Small updates that fix mistakes install themselves. You can turn that off under Updates.

## The version, and counting installations (record 0008, Decision 17)
version = Version
version-here = This site runs Componentor { $version }.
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
menu-placed-waits = Saved. Visitors see it there when the menu is published.
menu-items = Items
menu-items-help = Drag an item to move it, and sideways to put it under another one. With the keyboard, use the arrow keys on its handle.
menu-empty = Nothing in this menu yet
menu-empty-text = Add pages, the front page or an address below.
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
menu-edit-item = Edit { $name }
menu-edit-one = Edit an item
menu-again-back = Back to the menu
menu-open-item = Open it
menu-more-about = More about { $name }
menu-item-name = Name in the menu
menu-item-name-in = Name in { $language }
menu-item-name-help = Leave it empty to follow the title.
menu-item-name-front-help = Leave it empty for the word that the site uses.
menu-item-goes = Address
menu-add = Add to the menu
menu-add-find = Search for pages and posts
menu-add-chosen = Add what you ticked
menu-add-in = In the menu already
menu-add-more = There are more. Search to find them.
menu-add-found-nothing = Nothing found.
menu-add-front = Add the front page
menu-add-address = An address of your own
menu-add-address-help = Such as example.com, an email address or /contact.
menu-add-it = Add it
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
