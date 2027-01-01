# Tekstene i kontrollpanelet, på norsk bokmål. Samme navn i samme rekkefølge som i languages/en.ftl.
# Kort og enkelt: skriv hva som skjer, ikke hvordan det virker.

## Hvem som gjorde det. Vises i et lite merke, så høyst tre bokstaver.
you = Du
ai = KI

## Menyen
main-menu = Hovedmeny
open-menu = Åpne menyen
menu-dashboard = Oversikt
menu-posts = Innlegg
menu-pages = Sider
menu-users = Brukere
menu-log = Hendelseslogg
menu-updates = Oppdateringer
menu-plugins = Utvidelser
version-end = Versjon { $version }
menu-settings = Innstillinger
your-account = Kontoen din
your-profile = Profilen din
your-look = Språk og farger
your-account-there = Kontoen og nettstedene dine
sign-out = Logg ut

## Hvor langt et innlegg er kommet
status-draft = Utkast
status-published = Publisert
status-changed = Endret

## Det du kan gjøre
publish = Publiser
preview = Forhåndsvis
edit = Rediger
duplicate = Lag en kopi
cancel = Avbryt
close = Lukk
undo = Angre
redo = Gjør om
keep = Behold
undo-all = Angre alle
keep-all = Behold alle
move-to-trash = Legg i papirkurven
delete-page = Slett siden
new-page = Ny side
connect = Koble til
try-again = Prøv igjen
see-all = Se alle
actions = Handlinger
saved = Lagret

## Lister
column-title = Tittel
column-status = Status
column-changed = Sist endret
search-pages = Søk i sider
search-posts = Søk i innlegg
filter-status = Vis etter status
filter-all = Alle
filter-published = Publisert
filter-draft = Utkast
filter-changed = Endret
filter-trash = Papirkurv
filter-who = Endret av
filter-anyone = Av alle
filter-you = Av deg
filter-ai = Av KI
any-status = Alle statuser
choose-all = Velg alle
choose-one = Velg { $title }
choose-none = Velg ingen
chosen = { $count } valgt
more-about = Mer for { $title }
front-page = Forside
pagination = Sidetall
page-number = Side { $page }
page-of = Side { $page } av { $last }
previous-page = Forrige side
next-page = Neste side
loading-pages = Henter sider

## Skriving
breadcrumbs = Hvor du er
page-details = Om denne siden
page-settings = Side
history = Historikk
address = Adresse
parent-page = Ligger under
parent-none = Ingen side
in-search = Vis i søkemotorer
formatting = Formatering
text-style = Tekststil
style-text = Tekst
style-heading = Overskrift
style-small-heading = Liten overskrift
format-bold = Fet
format-italic = Kursiv
format-link = Lenke
format-list = Liste
format-quote = Sitat
review-count = { $count ->
    [one] 1 endring av KI
   *[other] { $count } endringer av KI
}
undone-by-you = Angret av deg
did-changed = Endret
did-added = La til
did-deleted = Slettet
did-published = Publiserte
optional = Valgfritt
role-administrator = Administrator
role-editor = Redaktør
role-author = Forfatter

## Kontrollpanelets egne sider
column-name = Navn
role = Rolle
no-role = Ingen rolle
email = E-postadresse
language = Språk
colors = Farger
colors-as-system = Som enheten
colors-as-light = Lyst
colors-as-dark = Mørkt
save = Lagre
remove = Fjern
confirm = Bekreft
copy = Kopier
copied = Kopiert
not-now = Ikke nå
never = Aldri
unknown = Ukjent
to-dashboard = Til kontrollpanelet
step-of = Trinn { $step } av { $last }
your-name = Navnet ditt
your-name-help = Andre på nettstedet ser det.
your-email = E-postadressen din
name-error = Skriv et navn på høyst 100 tegn.
email-error = Det er ikke en e-postadresse.
link-title = Åpne lenken din
link-text = Lim inn lenken her hvis den ikke åpnet seg selv.
link-code = Lenke
link-over = Den lenken virker ikke lenger. Den er brukt eller for gammel. Be om en ny.
continue = Fortsett
changed-meanwhile = Noen andre endret dette i samme øyeblikk. Prøv igjen.
missing-title = Ingenting her
missing-text = Denne siden finnes ikke, eller er borte.
refused-title = Du kan ikke gjøre dette
refused-text = Rollen din gir ikke lov til det. Spør en administrator på nettstedet.
slow-down-title = For mange forsøk
slow-down-text = { $minutes ->
    [one] Vent et minutt, og prøv igjen.
   *[other] Vent { $minutes } minutter, og prøv igjen.
}

## Oppsett
setup-closed-title = Dette nettstedet er ikke klart ennå
setup-closed-text = Er det ditt? Da setter du det opp med en lenke fra serveren.
setup-closed-more = Kjør dette på serveren for å få en:
setup-closed-from-there = Er det ditt? Logg inn med kontoen på componentor.com som du laget det med.
setup-language-title = Velkommen
setup-language-text = Hvilket språk vil du bruke? Det blir også det første språket på nettstedet.
setup-site-title = Nettstedet ditt
setup-site-text = Du blir den første administratoren.
setup-title-label = Navnet på nettstedet
setup-title-error = Skriv et navn på høyst 100 tegn til nettstedet.
setup-email-help = Du logger inn med den, eller trenger den hvis du ikke kommer inn. Ingen ser den på nettstedet.
setup-with-passkey = Lag nettstedet med en passnøkkel
setup-finish = Lag nettstedet
setup-without = Gå videre uten passord
setup-without-help = Da trenger du en ny lenke fra serveren hver gang du skal logge inn. «componentor-server login» lager en.
setup-back = Velg et annet språk
setup-too-late = Nettstedet er allerede satt opp, eller lenken er for gammel.
setup-done = Nettstedet ditt er klart.
setup-done-codes = Nettstedet ditt er klart. Ta vare på gjenopprettingskodene, så er du ferdig.

## Innlogging
sign-in = Logg inn
sign-in-text = Ansiktet, fingeravtrykket eller PIN-koden til enheten er nok.
sign-in-with-passkey = Logg inn med passnøkkel
sign-in-with-password = Logg inn med passord
sign-in-back = Tilbake til innloggingen
or = eller
sign-in-from-there = Fortsett med componentor.com
from-there-again = Det gikk ikke, eller det tok for lang tid. Prøv igjen.
from-there-stranger = Den kontoen kan ikke logge inn på dette nettstedet. Be den som driver nettstedet, om en invitasjon.
sign-in-lost = Mistet passnøkkelen eller glemt passordet?
sign-in-code-text = Bruk en av gjenopprettingskodene du tok vare på. Hver av dem virker én gang.
sign-in-link-title = Logg inn som { $name }
sign-in-link-over = Den lenken er brukt eller for gammel. Lag en ny på serveren.
signed-in-with-code = Du er logget inn, og koden er brukt opp. Legg til en ny passnøkkel nå, og fjern den du har mistet.
signed-in-with-code-password = Du er logget inn, og koden er brukt opp. Har du glemt passordet, kan du velge et nytt nå.
signed-in-with-code-both = Du er logget inn, og koden er brukt opp. Erstatt passnøkkelen du har mistet, eller passordet du har glemt.
signed-in-new-password = Du er logget inn. Har du glemt passordet, kan du velge et nytt nå.
no-codes-title = Har du ingen koder heller?
no-codes-text = Den som driver serveren, kan lage en innloggingslenke:
recovery-code = Gjenopprettingskode
code-wrong = Det stemte ikke. Se over, og prøv igjen.
confirm-title = Er det fortsatt deg?
confirm-text = Dette er en viktig endring, så vi sjekker først.
confirm-with-passkey = Bekreft med passnøkkel
confirm-with-password = Bekreft med passordet
confirm-with-code = Bruk en gjenopprettingskode i stedet
confirm-from-there = Bekreft med componentor.com
confirm-by-link = Du har verken passnøkkel eller passord. Lag en ny innloggingslenke på serveren, og åpne den:

## Passnøkler og gjenopprettingskoder
passkey = Passnøkkel
passkeys = Passnøkler
passkey-about = En passnøkkel er ansiktet, fingeravtrykket eller PIN-koden til enheten. Den kan ikke gjettes, eller skrives inn på feil side.
passkey-not-chosen = Ingenting ble valgt, eller det tok for lang tid. Prøv igjen.
passkey-already-there = Denne enheten har allerede en passnøkkel for deg.
passkey-wrong-address = Passnøkler virker ikke på denne adressen. Åpne nettstedet på dets egen adresse.
passkey-unsupported = Denne nettleseren kan ikke bruke passnøkler. Bruk en annen måte eller en annen nettleser.
passkey-other = Det gikk ikke. Prøv igjen om litt.
passkey-needs-script = Passnøkler trenger JavaScript. Slå det på i nettleseren.
passkey-wait = Du har prøvd mange ganger. Vent noen minutter.
passkey-too-late = Det tok for lang tid. Prøv igjen.
passkey-wrong = Den passnøkkelen virker ikke her. Prøv en annen.
passkey-copied = Passnøkkelen ble avvist, fordi noen kan ha kopiert den. Logg inn på en annen måte, og fjern den etterpå.
passkey-none = Du har ingen passnøkkel her.
passkey-not-made = Passnøkkelen kunne ikke lages. Prøv igjen.
passkey-added = Passnøkkelen er klar.
passkey-added-codes = Passnøkkelen er klar. Ta vare på gjenopprettingskodene nå.
passkey-removed = Passnøkkelen virker ikke her lenger. Du kan slette den fra enheten også.
passkey-last = Det er den eneste måten du kommer inn på. Legg til en passnøkkel til eller et passord først.
passkey-not-there = Du har ingen slik passnøkkel.
passkeys-full = Du har så mange passnøkler som én person kan ha. Fjern en først.
passkey-name = Navn
passkey-name-help = Så du kjenner den igjen, for eksempel «Mobilen min».
new-passkey = Legg til passnøkkel
new-passkey-make = Lag passnøkkelen
remove-passkey = Fjern { $name }
add-a-passkey = Du er logget inn. Legg til en passnøkkel, så kan du logge inn selv neste gang.
passkeys-off-title = Passnøkler virker ikke på denne adressen
passkeys-off-text = De trenger HTTPS og et domenenavn. Et passord virker her.
passkeys-off-profile = Passnøkler trenger HTTPS og et domenenavn, og det har ikke dette nettstedet ennå.
codes = Gjenopprettingskoder
new-codes = Få nye gjenopprettingskoder
codes-title = Ta vare på gjenopprettingskodene
codes-text = Hvis du mister passnøkkelen eller glemmer passordet, logger hver av disse deg inn én gang. Skriv dem ut, eller legg dem i en passordbok. Du kan ikke se dem igjen.
codes-type-one = Skriv inn en av dem, for å vise at du har dem
codes-not-yet = De virker når du har gjort dette.
codes-old = Da virker disse, og de gamle slutter å virke.
codes-done = Jeg har tatt vare på dem
codes-saved = Gjenopprettingskodene er lagret.
codes-not-one = Det er ikke en av kodene. Skriv av en nøyaktig som den er.
codes-too-late = Det tok for lang tid. Her er nye koder.
codes-left = { $count ->
    [0] Du har ingen. Uten dem er det bare den som driver serveren, som kan slippe deg inn hvis du mister passnøkkelen eller glemmer passordet.
    [one] Du har 1 igjen. Den logger deg inn én gang hvis du mister passnøkkelen eller glemmer passordet.
   *[other] Du har { $count } igjen. Hver av dem logger deg inn én gang hvis du mister passnøkkelen eller glemmer passordet.
}
needs-way-in-title = Du kan ikke logge inn selv ennå
needs-way-in-text = Uten passnøkkel eller passord trenger du en ny lenke fra serveren hver gang du skal logge inn.
needs-codes-title = { $count ->
    [0] Du har ingen gjenopprettingskoder
    [one] Du har 1 gjenopprettingskode igjen
   *[other] Du har { $count } gjenopprettingskoder igjen
}
needs-codes-text = De slipper deg inn hvis du mister passnøkkelen eller glemmer passordet.
proxy-title = Står det en proxy foran dette nettstedet?
proxy-text = Denne siden kom til serveren gjennom { $address }, slik proxyer sender sider videre. Serveren stoler ikke på den adressen.
proxy-if-yours = Er det din proxy, bør den som driver serveren, legge adressen inn i TRUSTED_PROXIES. Til det er gjort, deler alle besøkende én grense for innlogging, og en fremmed kan bruke den opp.
proxy-if-not = Er det ikke det, eller er du usikker, skal du ikke endre noe. Nettstedet virker, og å stole på feil adresse er verre.

## Passord
password = Passord
password-new = Velg et passord
password-help = Minst 12 tegn. Noen tilfeldige ord er lette å huske.
password-show = Vis passordet
password-use = Bruk et passord i stedet
passkey-use = Bruk en passnøkkel i stedet
password-about = For enheter som ikke har passnøkler. Du kan ha begge deler.
password-yours = Passordet ditt
password-since = Valgt { $date }
password-add = Legg til et passord
password-change = Bytt passord
password-change-text = Da blir du logget ut i andre nettlesere.
password-save = Lagre passordet
password-remove = Fjern passordet ditt
password-needed = Velg et passord først.
password-too-short = Det er for kort. Bruk minst 12 tegn.
password-too-long = Det er for langt. Bruk høyst 500 tegn.
password-common = Mange bruker det passordet, så det er lett å gjette. Prøv noen tilfeldige ord.
password-about-you = Det er for lett å gjette ut fra navnet ditt, adressen din eller navnet på nettstedet. Prøv noen tilfeldige ord.
password-unencrypted = Tilkoblingen til nettstedet er ikke kryptert, så andre på samme nettverk kan kanskje lese passordet ditt.
password-wrong = Adressen og passordet stemmer ikke. Se over, og prøv igjen.
password-wrong-here = Det er ikke passordet ditt. Se over, og prøv igjen.
password-added = Passordet er klart.
password-added-codes = Passordet er klart. Ta vare på gjenopprettingskodene nå.
password-changed = Passordet er byttet, og du er logget ut i andre nettlesere.
password-removed = Passordet er fjernet, og du er logget ut i andre nettlesere.
password-last = Det er den eneste måten du kommer inn på. Legg til en passnøkkel først.
password-not-there = Du har ikke noe passord.
add-a-password = Du er logget inn. Legg til et passord, så kan du logge inn selv neste gang.
changed-on = endret { $date }

## Startsiden
home-title = Velkommen, { $name }
home-text = Det har ikke skjedd noe på nettstedet ditt ennå.

## Brukere
invite = Inviter noen
invite-text = Du får en lenke som du sender selv. Den virker én gang, i 7 dager.
invite-make = Lag lenken
their-email = E-postadressen til den du inviterer
already-a-user = Noen med denne adressen er allerede bruker.
choose-a-role = Velg en rolle.
invited-title = Invitasjonen er klar
invited-text = Send denne lenken selv. Du kan ikke se den igjen når du går fra denne siden.
invited-link = Lenken
invite-email = Send den på e-post
invite-email-help = Du får også lenken, i tilfelle e-posten ikke kommer fram.
invited-emailed = Invitasjonen er på vei til { $email }. Kommer den ikke fram, kan du sende denne lenken selv. Du kan ikke se den igjen når du forlater denne siden.
invitation-email-subject = Du er invitert til { $site }
invitation-email-text = { $name } har invitert deg til { $site }. Åpne denne lenken for å si ja:

    { $link }

    Den virker én gang, i 7 dager. Vet du ikke hva dette gjelder, trenger du ikke å gjøre noe.
invitations = Invitasjoner
works-until = virker til { $date }
cancel-invitation = Trekk tilbake invitasjonen til { $email }
invitation-cancelled = Invitasjonen virker ikke lenger.
invitation-not-there = Den invitasjonen er allerede borte.
last-signed-in = Sist logget inn
invitation-title = Du er invitert til { $site }
invitation-accept = Godta med passnøkkel
invitation-accept-plain = Godta invitasjonen
invitation-over-title = Denne invitasjonen virker ikke lenger
invitation-over-text = Den er brukt, trukket tilbake eller for gammel. Be om en ny.
welcome-codes = Velkommen. Ta vare på gjenopprettingskodene, så er du ferdig.
role-changed = Rollen er endret.
own-role = Dette er din egen rolle. Med en mindre rolle kan du kanskje ikke endre den tilbake.
last-administrator = Nettstedet trenger en administrator, og dette er den eneste. Gjør noen andre til administrator først.
remove-user = Fjern fra nettstedet
remove-user-ask = Vil du fjerne { $name }?
remove-user-text = { $name } blir logget ut overalt, og kan ikke logge inn igjen. Alt som er skrevet, blir stående med navnet.
user-removed = { $name } er fjernet fra nettstedet.
role-contributor = Bidragsyter
role-subscriber = Abonnent
role-administrator-more = Kan gjøre alt, også med brukere og innstillinger.
role-editor-more = Skriver og publiserer, også det andre har skrevet.
role-author-more = Skriver og publiserer egne innlegg.
role-contributor-more = Skriver innlegg som andre publiserer.
role-subscriber-more = Har en profil, og ikke noe mer.

## Nettleserne dine
browsers = Her er du logget inn
browser-on-system = { $browser } på { $system }
this-browser = Denne nettleseren
added-on = Lagt til { $date }
used-on = sist brukt { $date }
sign-out-browser = Logg ut { $name }
sign-out-others = Logg ut alle andre steder
browser-signed-out = Den nettleseren er logget ut.
others-signed-out = Du er logget ut alle andre steder.

## Det besøkende ser rundt innholdet på et nettsted
site-skip = Hopp til innholdet
site-menu = Hovedmeny
site-open-menu = Meny
site-close-menu = Lukk
site-new-tab = (åpnes i en ny fane)
site-more-under = Mer under { $name }
site-footer-menu = Bunnmeny
site-home = Hjem
site-more = Flere innlegg
site-older = Eldre innlegg
site-newest = Nyeste innlegg
site-posts = Innlegg
site-no-posts = Her er det ikke noe ennå.
site-pages = Sider
site-every-address = Alle adresser
site-missing-title = Her er det ingenting
site-missing-text = Denne adressen har ingen side. Den kan være flyttet, eller det kan være en skrivefeil i adressen.
site-to-front = Gå til forsiden
site-back-to = Tilbake til «{ $title }»
site-form-on-title = Gå videre til { $host }
site-form-on-text = Neste steg er på { $host }, som er et annet nettsted enn dette.
site-form-on = Gå videre til { $host }
site-form-away-title = Dette kan ikke sendes akkurat nå
site-form-away-text = Ingenting ble sendt. Gå tilbake og prøv igjen om en stund. De fleste nettlesere husker det du skrev.
site-form-changed-title = Dette skjemaet er endret
site-form-changed-text = Ingenting ble sendt. Åpne siden på nytt, og fyll ut skjemaet slik det er nå.
site-form-elsewhere-title = Dette kom ikke fra siden med skjemaet
site-form-elsewhere-text = Ingenting ble sendt. Åpne siden, og fyll ut skjemaet der.
site-form-slow-title = Det ble mye på en gang
site-form-slow-text = Ingenting ble sendt. Vent i ti minutter, gå tilbake og prøv igjen.
site-example-title = Tittelen på et innlegg
site-example-text = Her står teksten i innlegget eller på siden. Dette er bare et eksempel, til du har publisert noe.
site-example-author = Kari Eksempel
no-title = Uten tittel

## Innlegg og sider
status-pending = Venter på godkjenning
status-scheduled = Planlagt
status-private = Privat
status-trash = I papirkurven
new-post = Nytt innlegg
new-entry = Ny
search-in = Søk i { $name }
filter-author = Vis etter forfatter
author-anyone = Av alle
author-you = Av deg
any-language = Alle språk
sort = Rekkefølge
sort-changed = Sist endret først
sort-created = Nyeste først
show = Vis
show-all = Vis alle
newer = Nyere
older = Eldre
restore = Gjenopprett
delete = Slett for godt
unpublish = Ta av nettstedet
choose-first = Velg noe først.
found-nothing = Fant ingenting
found-nothing-text = Prøv andre ord, eller vis alt.
trash-empty = Papirkurven er tom
nothing-written = Her er det ikke noe ennå
nothing-written-text = Det du skriver, er et utkast til du publiserer det.
delete-ask = { $count ->
    [one] Slette dette for godt?
   *[other] Slette disse { $count } for godt?
}
delete-lasts = Det kan ikke angres, og historikken forsvinner også.
done-publish = { $count ->
    [one] 1 er publisert.
   *[other] { $count } er publisert.
}
done-unpublish = { $count ->
    [one] 1 er tatt av nettstedet.
   *[other] { $count } er tatt av nettstedet.
}
done-trash = { $count ->
    [one] 1 er lagt i papirkurven.
   *[other] { $count } er lagt i papirkurven.
}
done-restore = { $count ->
    [one] 1 er et utkast igjen.
   *[other] { $count } er utkast igjen.
}
done-delete = { $count ->
    [one] 1 er slettet for godt.
   *[other] { $count } er slettet for godt.
}
one-publish = Det er publisert.
one-unpublish = Det er tatt av nettstedet, og er et utkast nå.
one-discard = Endringene er forkastet.
one-trash = Det ligger i papirkurven.
one-restore = Det er et utkast igjen.
changed-since = Noen har endret dette siden du åpnet det. Se på det på nytt først.
address-taken = Noe annet har den adressen. Denne er ledig: { $free }
address-taken-now = Noe annet har den adressen. Velg en annen.
address-wrong = Bruk små bokstaver, tall og bindestreker.
field-missing = Fyll ut «{ $field }» først.
field-wrong = «{ $field }» har en verdi som ikke passer.
too-much = { $minutes ->
    [one] Du har gjort mye på kort tid, og dette ble ikke gjort. Vent et minutt, og prøv igjen.
   *[other] Du har gjort mye på kort tid, og dette ble ikke gjort. Vent { $minutes } minutter, og prøv igjen.
}
needs-title = Det trengs en tittel eller en overskrift med bokstaver eller tall før dette kan publiseres. Adressen lages av den.
above-unpublished = Siden over denne har ingen adresse ennå. Publiser den først.
in-trash-first = Dette ligger i papirkurven. Gjenopprett det først.
not-possible = Det går ikke nå.

## Siden der du skriver
title = Tittel
title-hint = Tittel
write-hint = Skriv her
content = Innhold
needs-script = Du trenger JavaScript for å skrive. Slå det på i nettleseren.
nothing-yet = Det er ikke skrevet noe ennå.
saving = Lagrer
not-saved = Ikke lagret
offline-title = Du er uten nett
offline-text = Det du skriver, tas vare på i denne nettleseren og lagres når forbindelsen er tilbake.
offline-kept = Nettstedet svarer ikke. Det du skriver, tas vare på i denne nettleseren.
offline-unkept = Denne nettleseren kan ikke ta vare på det du skriver. La siden stå åpen til det er lagret.
stopped-title = Dette blir ikke lagret
signed-out-text = Du er logget ut. Logg inn i en annen fane, og prøv igjen. Det du skrev, er tatt vare på i denne nettleseren.
other-person-text = En annen er logget inn i denne nettleseren nå, så ikke mer lagres fra denne siden. Logg inn som deg selv i en ny fane, så fortsetter den. Det du har gjort, er tatt vare på i denne nettleseren.
may-not-text = Du har ikke lenger lov til å endre dette. Kopier det du vil beholde.
gone-text = Noen har slettet dette. Kopier det du vil beholde.
in-trash-text = Noen har lagt dette i papirkurven. Gjenopprett det for å skrive videre. Det du skrev, er tatt vare på i denne nettleseren.
save-failed-text = Nettstedet klarte ikke å lagre dette. Det du skrev, er tatt vare på i denne nettleseren.
overwritten-title = Du skrev over noe nytt
overwritten-text = { $name } endret den samme teksten mens du skrev. Dette stod der:
overwritten-own = Du endret den samme teksten i et annet vindu. Dette stod der:
overwritten-ai = { $name } (KI) endret den samme teksten mens du skrev. Dette stod der:
overwritten-someone = En annen
overwritten-removed = Den var fjernet.
stranded-title = Noe du skrev tidligere, er ikke her
stranded-text = Denne nettleseren har tatt vare på det siden sist, og det kan ikke settes tilbake av seg selv. Kopier det du trenger. Når du lukker denne meldingen, er det borte fra nettleseren.
see-history = Se historikken
view-page = Se det på nettstedet
restored-text = Det du skrev sist i denne nettleseren, var ikke lagret. Det er tilbake, og lagres nå.
too-long = Dette er for mye for én side. Kort det ned for å lagre resten.
too-much-text = Du har lagret mye på kort tid. Det du skriver, tas vare på i denne nettleseren og lagres så snart nettstedet tar imot mer.
disk-full-title = Det er ikke plass til mer
disk-full-text = Disken som nettstedet ligger på, er nesten full, så dette ble ikke lagret. Slett bilder du ikke trenger, og tøm papirkurven, så blir det plass igjen.
disk-full-kept = Disken som nettstedet ligger på, er nesten full. Det du skriver, tas vare på i denne nettleseren. Slett bilder du ikke trenger, tøm papirkurven og lagre på nytt.
cant-edit-this = Denne delen kan ikke redigeres her ennå. Den blir stående som den er.
built-part = Laget med nettstedsbyggeren. Du kan skrive tekstene her. Alt annet blir stående som det er.
built-heading = Overskrift
built-text = Tekst
built-item = Punkt i liste
built-button = Knapp
built-link = Lenke
moved-up = Flyttet opp
moved-down = Flyttet ned
publish-changes = Publiser endringene
undo-clashed = En annen har endret det samme etterpå, så det kan ikke angres.
undone-step = Angret
redone-step = Gjort om igjen
status-help-draft = Bare de som arbeider med nettstedet, ser det.
status-help-published = Besøkende ser det.
status-help-changed = Besøkende ser det uten de nyeste endringene.
status-help-trash = Gjenopprett det for å endre det.
status-help-other = Besøkende ser det ikke.
by-author = Skrevet av { $name }
published-on = Publisert
address-help = Lar du den stå tom, lages den av tittelen eller den første overskriften når du publiserer.
address-change-help = Hvis du endrer den, fører den gamle adressen til den nye når du publiserer.
later-fields = Kan ikke fylles ut her ennå: { $names }
row-add = Legg til i { $name }
row-add-above = Legg til over
row-add-pictures = Legg til bilder
row-add-file = Velg en fil
row-find = Søk etter navn
row-which = Hva vil du legge til?
rows-drop = Du kan også slippe filer her.
rows-full = { $count ->
    [one] Det er bare plass til én.
   *[other] Det er bare plass til { $count }.
}
rows-fold = Fold sammen alle
rows-open = Åpne alle
row-empty = Tom
row-number = Rad { $number }
row-at = { $name }, nummer { $at } av { $count }
row-move = Flytt { $name }
row-copied = { $name } er duplisert.
row-gone = { $name } er fjernet.
row-remove = Fjern
row-lands-after = Etter { $name }
row-lands-first = Øverst
row-lands-nowhere = Det er bare plass til { $count } her.
row-wrong = Noe i denne raden er ikke riktig.
row-decoration = Bare pynt
row-undescribed = Ingen beskrivelse
row-picture-gone = Det er ikke lenger i biblioteket.
row-file = En fil
row-sending = Laster opp { $name }
row-not-sent = Den ble ikke lastet opp. Sjekk at du er på nett.
row-pointed-gone = Dette er ikke lenger på nettstedet.
row-pointed-hidden = Noe du ikke kan se
choose = Velg
link-address = Adresse
link-words = Tekst
link-shown = Teksten som vises
yes = Ja
discard = Forkast endringene
discard-ask = Forkaste endringene?
discard-text = Alt som er endret siden det ble publisert, forsvinner for alle. Du finner det fortsatt i historikken.
more-actions = Mer
style-level = Overskrift { $level }
format-numbers = Nummerert liste
format-in = Rykk inn
format-out = Rykk ut
format-up = Flytt opp
format-down = Flytt ned
format-redo = Gjør om
link-add = Lenke
link-remove = Fjern lenken
link-wrong = Skriv en nettadresse, en e-postadresse eller en adresse på dette nettstedet som begynner med /.
done = Ferdig
keys = Hurtigtaster
keys-leave = Tab går videre til neste felt.
key-new = Nytt avsnitt
key-line = Ny linje i samme avsnitt
preview-note = Forhåndsvisning. Bare de som arbeider med nettstedet, ser dette.
preview-plugins = Utvidelsene kan endre litt på denne siden for besøkende.
preview-back = Tilbake til redigeringen

## Historikken
history-create = Laget
history-edit = Redigert
history-publish = Publisert
history-unpublish = Tatt av nettstedet
history-discard = Forkastet endringene
history-trash = Lagt i papirkurven
history-restore = Gjenopprettet
history-undo = Tok tilbake en endring
history-keep = Beholdt det KI-verktøy hadde endret
history-delete = Slettet for godt
history-follow = Endret sammen med et annet språk
show-change = Hva ble endret
hide-change = Skjul
change-first = Her begynte det.
change-nothing = Ingenting i teksten ble endret.
was = Før
now = Etter
part-block = Tekst
part-added = lagt til
part-removed = fjernet
part-moved = flyttet
part-order = I en annen rekkefølge
part-marks = fet eller kursiv endret
part-links = lenke endret
link-on = Lenke på
link-goes-to = går til { $host }
link-none = Ingen lenke
part-style = stil endret
value-empty = Ingenting
value-not-there = Det er fjernet
value-yes = Ja
value-no = Nei
undo-change = Ta tilbake denne endringen
undo-sitting = Ta tilbake hele økten
undo-sitting-help = En økt er alt samme person eller verktøy gjorde uten en pause på 30 minutter, også på andre sider.
undone = Det er tatt tilbake. Det er også en endring, så du kan ta den tilbake igjen.
undo-refused-title = Dette kan ikke tas tilbake alene
undo-refused-text = Noen har endret de samme delene siden. Ingenting er endret. Her er begge, så du kan bestemme.
is-now = Nå
would-be = Hvis det tas tilbake
open-to-edit = Åpne det, og endre det selv

## Startsiden, når det er noe på nettstedet
home-waiting = Ikke publisert ennå
home-recent = Sist endret

## Innstillingene, og KI-verktøyene som er koblet til
ai-connections = KI-tilkoblinger
ai-connections-text = Koble til Claude eller et annet KI-verktøy, og be det skrive og endre ting på nettstedet. Du ser hva det gjør, og kan angre det det endrer i innholdet.
connection-address = Adressen du limer inn i verktøyet
connection-https-title = KI-verktøy kan ikke kobles til ennå
connection-https-text = Nettstedet trenger HTTPS og en egen adresse. Den som driver serveren, setter den som APP_URL.
connection-local-title = Bare programmer på denne maskinen når denne adressen
connection-local-text = Claude Code kan kobles til. Claude, ChatGPT og Gemini i nettleseren kan ikke det, fordi de trenger en offentlig adresse med HTTPS.
how-to-connect = Slik kobler du til
how-to-connect-text = Trinnene kommer fra verktøyenes egne hjelpesider. Navnene på ting endrer seg nå og da.
how-claude-1 = Åpne Claude i nettleseren. Gå til Customize, og så Connectors.
how-claude-2 = Velg Add, og så Add custom connector.
how-claude-3 = Lim inn adressen over, og velg Add.
how-claude-4 = Velg Connect. Du kommer tilbake hit, og bestemmer hva Claude får gjøre.
how-code-1 = Kjør dette i en terminal:
how-code-2 = Logg så inn med dette. Nettleseren åpnes, og du bestemmer hva Claude Code får gjøre:
how-code-3 = Start Claude Code, og be om noe på my-site.
how-chatgpt-1 = Åpne ChatGPT i nettleseren. Gå til Plugins, og legg til en egen MCP-server. I et arbeidsområde kan det hende at en administrator må tillate det først.
how-chatgpt-2 = Gi den et navn, lim inn adressen over, og velg OAuth.
how-chatgpt-3 = Koble til. Du kommer tilbake hit, og bestemmer hva ChatGPT får gjøre.
how-gemini-1 = Åpne Gemini i nettleseren. Gå til Settings, og så Connected Apps. Foreløpig tilbyr Google dette bare i USA og på engelsk.
how-gemini-2 = Legg til en egen app, og lim inn adressen over.
how-gemini-3 = Koble til. Du kommer tilbake hit, og bestemmer hva Gemini får gjøre.
your-connections = Dine tilkoblinger
no-connections = Ingenting er koblet til ennå.
others-connections = Andres tilkoblinger
connection-of = { $tool }, for { $name }
connection-from = fra { $host }
this-computer = et program på denne maskinen
connection-last-used = sist brukt { $date }
connection-renew-by = forny innen { $date }
connection-manage = Endre
connection-manage-one = Endre { $tool }
disconnect = Koble fra
disconnect-one = Koble fra { $tool }
disconnected = { $tool } er koblet fra, og kan ikke gjøre noe her lenger.
connection-not-there = Den tilkoblingen var allerede over.
connections-full = Du har { $most } tilkoblinger, og det er det meste én person kan ha. Koble fra en av dem først.
right-read = Lese innhold
right-read-help = Også utkast.
right-write = Skrive i utkast
right-write-help = Og lage nye. Besøkende ser ingenting før det er publisert.
right-trash = Flytte til papirkurven
right-trash-help = Du kan gjenopprette det. Ingenting slettes for godt.
right-upload = Laste opp bilder og skrifter
right-upload-help = Bilder legges i biblioteket, merket som lagt inn av KI, og du kan fjerne dem. Bare administratorer kan legge til skrifter.
right-upload-off = Rollen din kan ikke laste opp bilder.
right-templates = Arbeide med maler
right-templates-help = Toppen, bunnen og det andre rundt hver side. Det som står på sidene, er det samme som før.
right-templates-off = Rollen din kan ikke endre maler.
right-css = Skrive CSS
right-css-help = For en side eller et element, i utkast. Hvis det også kan publisere, gjelder det hele nettstedet.
right-css-off = Bare en administrator kan tillate dette.
right-plugins = Bruke det utvidelsene har i API-et
right-plugins-help = For eksempel ordrene og kundene i en butikk. Det kan bare endre dem hvis det også får skrive.
right-types = Lage innholdstyper
right-types-help = For eksempel oppskrifter eller arrangementer, med egne felter.
right-types-off = Bare en administrator kan tillate dette.
right-publish = Publisere
right-publish-help = Besøkende ser det med en gang.
right-publish-off = Dette nettstedet lar ikke KI-verktøy publisere.
right-publish-where = Du kan endre det under KI-tilkoblinger i innstillingene.
right-read-short = leser
right-write-short = skriver utkast
right-trash-short = flytter til papirkurven
right-upload-short = laster opp bilder og skrifter
right-templates-short = arbeider med maler
right-css-short = skriver CSS
right-plugins-short = bruker det utvidelsene har
right-types-short = lager innholdstyper
right-publish-short = publiserer
right-nothing = får ikke gjøre noe
rights = Hva det får gjøre
rights-limits = Det får aldri gjøre mer enn du kan. Det kan ikke endre brukere, innlogging eller andre tilkoblinger, og det kan ikke slette noe for godt.
connection-until = Når den er over
connection-until-text = Forny den før { $date }. Hvis ingen bruker den, er den over allerede { $unused }. Hver gang den brukes, får den 7 dager til.
connection-renew-now = Forny i 30 dager
connection-renewed = Tilkoblingen er fornyet i 30 dager.
connected-on = Koblet til
sent-back-to = Sender folk tilbake til
ai-publishing = Publisering med KI-verktøy
ai-publishing-text = Av betyr at ingen KI-verktøy kan publisere eller ta noe av nettstedet, uansett hva tilkoblingen sier. Når det er på, trenger hver tilkobling fortsatt tillatelse.
ai-publishing-allow = KI-verktøy får publisere
ai-publishing-on = KI-verktøy kan publisere nå, hvis tilkoblingen har tillatelse.
ai-publishing-off = Ingen KI-verktøy kan publisere nå.

## Et KI-verktøy i nettleseren, som arbeider på en åpen side i kontrollpanelet. Det er vi som spør her, og ikke verktøyet
ai-in-the-browser = Verktøy i nettleseren
ai-asks-publish = Publisere «{ $name }»?
ai-asks-publish-help = Et KI-verktøy i nettleseren din ber om dette. Da kan alle se det. Hvis du ikke har bedt verktøyet om det, svarer du nei.
ai-asks-publish-yes = Publiser
ai-asks-trash = Flytte «{ $name }» til papirkurven?
ai-asks-trash-help = Et KI-verktøy i nettleseren din ber om dette. Du kan hente det tilbake fra papirkurven. Hvis du ikke har bedt verktøyet om det, svarer du nei.
ai-asks-trash-live = Et KI-verktøy i nettleseren din ber om dette. Da kan ikke besøkende se det lenger. Du kan hente det tilbake fra papirkurven. Hvis du ikke har bedt verktøyet om det, svarer du nei.
ai-asks-trash-picture = Et KI-verktøy i nettleseren din ber om dette. Sider som bruker bildet, får en tom plass. Du kan hente det tilbake fra papirkurven. Hvis du ikke har bedt verktøyet om det, svarer du nei.
ai-asks-trash-yes = Flytt til papirkurven
ai-asks-undo = Angre en endring av «{ $name }»?
ai-asks-undo-help = Et KI-verktøy i nettleseren din vil angre noe som et KI-verktøy har gjort. Det er også en endring, så du kan angre den igjen.
ai-asks-undo-yes = Angre endringen
ai-asks-type = Lage innholdstypen «{ $name }»?
ai-asks-type-help = Et KI-verktøy i nettleseren din ber om dette. Den får en plass i menyen for alle som arbeider her.
ai-asks-type-yes = Lag den
ai-asks-place = Endre hva «{ $name }» viser?
ai-asks-place-help = Et KI-verktøy i nettleseren din vil velge hvilken meny som står der. Alle som besøker nettstedet, ser det med en gang.
ai-asks-place-yes = Endre
ai-asks-no = Nei

## Å koble til et KI-verktøy
join-title = Koble til et KI-verktøy?
join-text = Det vil arbeide med dette nettstedet som deg ({ $email }).
join-title-api = La et program bruke nettstedet?
join-text-api = Det vil bruke API-et til nettstedet som deg ({ $email }).
join-name = Det kaller seg
join-no-name = Det oppgir ikke noe navn
join-name-from = Det sier { $host }.
join-name-unchecked = Ingen har sjekket det.
join-goes-to = Svaret ditt går til
join-false-title = Dette er kanskje ikke { $name }
join-false-text = Det bruker det navnet, men hører til { $host }. Koble det til bare hvis du vet hva det er.
join-false-computer = Et program på maskinen din bruker det navnet. Koble det til bare hvis du startet det selv akkurat nå.
join-computer-title = Dette er et program på maskinen din
join-computer-text = Koble det til bare hvis du selv startet det akkurat nå.
join-ends = Du må fornye den innen 30 dager, og du kan avslutte den når som helst.
join-no = Ikke koble til
join-problem-title = Dette kan ikke kobles til
join-no-https = KI-verktøy kan ikke kobles til dette nettstedet ennå, fordi det ikke har en egen adresse med HTTPS.
join-over = Dette tok for lang tid, eller ble startet i en annen nettleser. Begynn på nytt i KI-verktøyet.
join-not-registered = Nettstedet kjenner ikke verktøyet lenger. Fjern tilkoblingen i KI-verktøyet, og legg den til på nytt.
join-no-document = Verktøyet forteller hvem det er på en egen side, og den siden kan ikke leses eller stemmer ikke. Prøv igjen senere.
join-no-way-back = Verktøyet vil sende deg til en adresse som ikke er dets egen. Ingenting er koblet til. Hvis noen sendte deg en lenke som førte hit, bør du ikke bruke den.
join-wrong = Verktøyet spurte på en måte som nettstedet ikke forstår.
join-other-site = Verktøyet spurte etter et annet nettsted enn dette. Sjekk at adressen i verktøyet er riktig.
join-back = Tilbake til { $host }
preview-over-title = Denne forhåndsvisningen er over
preview-over-text = Lenker til forhåndsvisning virker i 15 minutter. Be KI-verktøyet om en ny.
preview-shared-note = Forhåndsvisning. Besøkende ser ikke dette.
preview-shared-open = Åpne i oversikten

## Endringer av KI og fra andre mens en side er åpen
live-said = Siden er oppdatert med det noen andre nettopp endret.
meanwhile = Noen andre har endret dette i mellomtiden
meanwhile-empty = ingenting
meanwhile-take = Bruk det andre skrev
meanwhile-keep = Behold mitt
meanwhile-gone = Det du hadde åpent, er ikke her lenger. Noen andre har endret eller fjernet det.
meanwhile-gone-typed = Det du skrev, står her fortsatt, så du kan kopiere det.
meanwhile-plain = Noen andre har endret dette i mellomtiden, så ingenting er lagret ennå. Under hvert felt som dere begge har endret, ser du hva den andre skrev. Lagre på nytt for å beholde det som står i feltene.
meanwhile-not-saved = Det er ikke lagret. Det du skrev, står her fortsatt, så du kan kopiere det.
meanwhile-theirs = Noen andre skrev:
heard-change = { $name } endret denne siden.
marks = Endringer av KI
review-text = Les dem, og behold eller angre hver av dem.
mark-by = Koblet til av { $name }
mark-by-in-browser = I nettleseren til { $name }
mark-added = la til dette
mark-removed = fjernet dette
mark-moved = flyttet dette
mark-text = endret teksten
mark-link = endret en lenke
mark-setting = endret utseendet
mark-value = endret dette
mark-clash-title = Det er endret igjen
mark-clash-text = Noen endret det samme etter at du så det, så ingenting ble gjort. Se på det slik det er nå, og bestem deg på nytt.
kept = Beholdt

## Det KI-verktøyene gjorde, på startsiden
home-ai = KI-verktøy siden sist du var her
home-ai-first = Det KI-verktøyene gjorde
home-ai-times = { $count } endringer
home-ai-all = Hendelseslogg

## Hendelsesloggen
log-search = Søk i titler
log-what = Hva
log-what-any = Alt
log-what-content = Innhold
log-what-sign-in = Innlogging
log-what-users = Brukere
log-what-settings = Innstillinger
log-what-connections = KI-tilkoblinger
log-what-plugins = Utvidelser
log-what-refused = Ikke tillatt
log-person = Hvem
log-person-any = Alle
log-through = Hvordan
log-through-any = Folk og KI-verktøy
log-through-people = Folk selv
log-through-ai = KI-verktøy
log-happened = Hva som skjedde
log-who = Hvem
log-when = Når
log-for = for { $name }
log-times = { $count } ganger
log-someone = Noen som har sluttet
log-server = Serveren
log-entry-hidden = Noe du ikke kan se
log-nothing-text = Ingenting fra de siste 12 månedene passer med dette.
log-kept = Loggen går 12 måneder tilbake. Ingen kan endre eller slette enkelte linjer.
log-other = Endret noe
log-create-type = Laget en innholdstype
log-change-type = Endret en innholdstype
log-discard-type = Forkastet utkastet til en innholdstype
log-publish-type = Publiserte en innholdstype
log-delete-type = Slettet en innholdstype
log-change-design = Endret designet på nettstedet
log-signed-in = Logget inn
log-confirmed = Bekreftet identiteten sin
log-confirm-failed = Klarte ikke å bekrefte identiteten sin
log-second-step-failed = Kom ikke forbi det andre trinnet ved innlogging
log-signed-out-everywhere = Logget ut alle andre nettlesere
log-sign-in-link-made = En innloggingslenke ble laget på serveren
log-passkey-added = La til en passnøkkel
log-passkey-removed = Fjernet en passnøkkel
log-passkey-refused = En passnøkkel ble avvist, fordi den kan være kopiert
log-password-added = La til et passord
log-password-changed = Byttet passord
log-password-removed = Fjernet passordet sitt
log-sign-in-failed = Klarte ikke å logge inn
log-two-factor-on = Slo på det andre trinnet
log-two-factor-off = Slo av det andre trinnet
log-app-added = La til en autentiseringsapp
log-app-removed = Fjernet en autentiseringsapp
log-recovery-codes-added = Laget gjenopprettingskoder
log-recovery-codes-replaced = Laget nye gjenopprettingskoder
log-recovery-code-used = Brukte en gjenopprettingskode
log-user-invited = Inviterte noen
log-invitation-cancelled = Trakk tilbake en invitasjon
log-invitation-accepted = Tok imot en invitasjon
log-role-changed = Endret rollen til en bruker
log-user-removed = Fjernet en bruker
log-name-changed = Endret navnet sitt
log-site-set-up = Satte opp nettstedet
log-site-restored = Gjenopprettet nettstedet fra en sikkerhetskopi
log-site-downloaded = Lastet ned hele nettstedet
log-everyone-signed-out = Logget ut alle
log-old-copy-deleted = Slettet en gammel kopi fra før en oppgradering
log-replaced-site-deleted = Slettet et gammelt nettsted som en sikkerhetskopi hadde erstattet
log-ai-publishing-on = Lot KI-verktøy publisere
log-ai-publishing-off = Stoppet KI-verktøy fra å publisere
log-contact-on = Lot componentor.com telle nettstedet
log-contact-off = Stanset at componentor.com teller nettstedet
log-update-started = Ba om en ny versjon:
log-updated = Installerte en ny versjon:
log-update-failed = En ny versjon virket ikke:
log-going-back-started = Ba om å gå tilbake til versjon
log-went-back = Gikk tilbake til versjon
log-going-back-failed = Kunne ikke gå tilbake til versjon
log-update-checks-on = Lot nettstedet spørre etter nye versjoner
log-update-checks-off = Stanset at nettstedet spør etter nye versjoner
log-patches-on = Lot små oppdateringer installere seg selv
log-patches-off = Stanset at små oppdateringer installerer seg selv
log-connection-added = Koblet til et KI-verktøy
log-connection-changed = Endret hva et KI-verktøy kan gjøre
log-connection-renewed = Fornyet tilkoblingen til et KI-verktøy
log-connection-ended = Koblet fra et KI-verktøy
log-connection-stolen = En tilkobling ble avsluttet, fordi nøkkelen kan være stjålet
log-plugin-installed = Installerte en utvidelse:
log-plugin-updated = Oppdaterte en utvidelse:
log-plugin-on = Slo på en utvidelse:
log-plugin-off = Slo av en utvidelse:
log-plugin-went-back = Gikk tilbake til en tidligere versjon av en utvidelse:
log-plugin-removed = Fjernet en utvidelse:
log-plugin-brought-back = Hentet tilbake en utvidelse:
log-plugin-paused = Satte en utvidelse som feilet, på pause:
log-plugin-resumed = Lot en utvidelse på pause fortsette:
log-plugin-failed = En utvidelse kunne ikke tas i bruk:
log-plugin-key-approved = Stolte på en ny nøkkel, for en utvidelse:
log-plugin-key-withdrawn = Sluttet å stole på en nøkkel for utvidelser:
log-plugin-settings = Endret innstillingene for en utvidelse:
log-plugin-copied = Tok en kopi av det en utvidelse har lagret:
log-personal-data-copied = Tok en kopi av det utvidelsene har om en person
log-personal-data-deleted = Slettet det utvidelsene har om en person
log-plugin-key = nøkkelen «{ $name }»
log-plugin-key-off = nøkkelen «{ $name }», som slo av { $plugins }
log-plugin-may = får gjøre: { $what }
log-plugin-nothing = ber ikke om noe
log-with-passkey = med en passnøkkel
log-with-password = med et passord
log-with-app = med en autentiseringsapp
log-with-recovery-code = med en gjenopprettingskode
log-with-invitation = med en invitasjon
log-with-setup = da nettstedet ble satt opp
log-with-server-link = med en lenke fra serveren
log-with-componentor = med componentor.com
log-picture-upload = Lastet opp et bilde:
log-picture-change = Endret det som beskriver et bilde:
log-picture-replace = Byttet ut et bilde:
log-picture-bring-back = Hentet tilbake en tidligere versjon av et bilde:
log-picture-trash = Flyttet et bilde til papirkurven:
log-picture-restore = Gjenopprettet et bilde:
log-picture-delete = Slettet et bilde for godt:
log-refused-find = Fikk ikke lov til å søke
log-refused-read = Fikk ikke lov til å lese
log-refused-history = Fikk ikke lov til å se historikken
log-refused-preview = Fikk ikke lov til å forhåndsvise
log-refused-create = Fikk ikke lov til å lage noe nytt
log-refused-edit = Fikk ikke lov til å redigere
log-refused-discard = Fikk ikke lov til å forkaste endringer
log-refused-publish = Fikk ikke lov til å publisere
log-refused-unpublish = Fikk ikke lov til å ta noe av nettstedet
log-refused-trash = Fikk ikke lov til å legge i papirkurven
log-refused-restore = Fikk ikke lov til å gjenopprette
log-refused-delete = Fikk ikke lov til å slette
log-refused-use-picture = Fikk ikke lov til å se bildene
log-refused-upload-picture = Fikk ikke lov til å laste opp et bilde
log-refused-change-picture = Fikk ikke lov til å endre et bilde
log-refused-replace-picture = Fikk ikke lov til å bytte ut et bilde
log-refused-trash-picture = Fikk ikke lov til å flytte et bilde til papirkurven
log-refused-restore-picture = Fikk ikke lov til å gjenopprette et bilde
log-refused-delete-picture = Fikk ikke lov til å slette et bilde
log-refused-create-type = Fikk ikke lov til å lage en innholdstype
log-refused-change-type = Fikk ikke lov til å endre en innholdstype
log-refused-discard-type = Fikk ikke lov til å forkaste utkastet til en innholdstype
log-refused-publish-type = Fikk ikke lov til å publisere en innholdstype
log-refused-delete-type = Fikk ikke lov til å slette en innholdstype
log-refused-users = Fikk ikke lov til å endre brukere
log-refused-settings = Fikk ikke lov til å endre innstillingene
log-refused-connections = Fikk ikke lov til å avslutte tilkoblingen til noen andre
log-refused-plugins = Fikk ikke lov til å endre utvidelsene
log-refused-other = Fikk ikke lov til noe

# Opplasting av bilder. `upload-broken` og de etter den er også i svarene fra API-et.
upload-broken = Forbindelsen ble borte før hele filen var her. Prøv igjen når du har en bedre.
upload-not-fetched = Vi fant ikke noe bilde på denne adressen. Det virker når adressen er offentlig, starter med https:// og fører rett til et bilde. Du kan også sende selve filen.
upload-no-place = Du har allerede mange bilder på vei. Dette kan bli med så snart ett av dem er ferdig.
upload-disk-full = Disken på serveren er nesten full, så det er ikke plass til dette bildet akkurat nå. Prøv igjen om ti minutter. Er den fortsatt full da, kan du slette bilder du ikke trenger og tømme papirkurven, eller be den som tar seg av serveren, om å lage plass.
upload-paused = To av bildene dine tok lengre tid enn vi kan vente, så opplastingen tar en pause. Du kan fortsette om { $minutes ->
    [one] ett minutt
   *[other] { $minutes } minutter
}. Det hjelper som regel å lagre de to på nytt i et bildeprogram.
upload-no-room = Biblioteket er fullt. Slett bilder du ikke trenger, og tøm papirkurven, så blir det plass igjen.
video-not-one = Vi fant ingen video i denne filen. MP4 virker.
video-not-everywhere = Noen nettlesere kan ikke spille av denne videoen. Lagre den som MP4 med H.264, som alle klarer. På en iPhone er det «Mest kompatibel» under Kamera og Formater.
video-broken = Denne videoen slutter midt i, eller noe i den er ødelagt. Lagre den en gang til, og prøv igjen.
picture-not-one = Vi fant ikke noe bilde i denne filen. JPEG, PNG, WebP, GIF og SVG virker.
picture-heic = HEIC vises bare på noen enheter. Lagre bildet som JPEG, så kan alle se det.
picture-other-format = Denne typen bilde vises bare i noen nettlesere. Lagre det som JPEG eller PNG, så kan alle se det.
picture-tiff = TIFF-filer og råfiler fra kameraer vises ikke i nettlesere. Lagre bildet som JPEG, så kan alle se det.
picture-document = Dette er et dokument med bilder i. Lagre siden eller bildet du vil ha, som JPEG eller PNG, og last opp det.
picture-compressed = Denne filen er pakket. Pakk den ut, og last opp bildene som er i den.
picture-too-large = En fil kan ha opptil { $most } MB, og denne har mer. Gjør den litt mindre, så får den plass.
picture-too-many-pixels = Bildet har { $width } × { $height } piksler, og det er plass til { $most } millioner til sammen. Gjør det litt mindre, så får det plass.
picture-too-heavy = Bildet har { $width } × { $height } piksler, og det er mer enn denne serveren har minne til. Med { $most } millioner piksler til sammen, eller som vanlig JPEG, får det plass.
picture-too-much-motion = { $frames ->
    [one] Dette bildet som beveger seg, er større enn det er plass til.
   *[other] Dette bildet som beveger seg, har { $frames } bilder, og til sammen er de mer enn det er plass til.
} Gjør det kortere eller mindre, så får det plass.
picture-too-narrow = Bildet er så langt og smalt at nettlesere ikke kan vise det. Beskjær det, og prøv igjen.
picture-print-colors = Bildet har farger for trykk (CMYK), og de ser feil ut på en skjerm. Lagre det med RGB-farger, så blir de riktige.
picture-cut-off = Det ser ut til at slutten av filen mangler. Kopier eller last den ned på nytt, og prøv igjen.
picture-damaged = Vi klarte ikke å lese hele filen. Åpne den i et bildeprogram, og lagre den på nytt. Det hjelper ofte.
picture-unusual = Dette er en sjelden type bildefil som vi ikke kan lese ennå. Lagre den som vanlig JPEG eller PNG, så virker det.
picture-too-slow = Dette bildet tok lengre tid enn vi kan vente, kanskje fordi serveren har mye å gjøre. Prøv igjen om litt, eller gjør det mindre eller enklere.
picture-no-memory = Serveren ble ikke ferdig med dette bildet. Prøv igjen om litt. Hjelper ikke det, så åpne det i et bildeprogram og lagre det på nytt, eller gjør det mindre.
drawing-script = Den har et skript inni seg{ $line ->
    [0] { "" }
   *[other] , på linje { $line }
}
drawing-event-handler = Den kjører kode når noen åpner den eller peker på den{ $line ->
    [0] { "" }
   *[other] , på linje { $line }
}
drawing-code-link = Den har en lenke som kjører kode{ $line ->
    [0] { "" }
   *[other] , på linje { $line }
}
drawing-web-page = Den har en bit av en nettside inni seg{ $line ->
    [0] { "" }
   *[other] , på linje { $line }
}
drawing-external = Den henter noe fra en annen adresse{ $line ->
    [0] { "" }
   *[other] , på linje { $line }
}
drawing-embedded-file = Den har en fil inni seg som ikke er et bilde{ $line ->
    [0] { "" }
   *[other] , på linje { $line }
}
drawing-document-type = Den har en uvanlig dokumenttype{ $line ->
    [0] { "" }
   *[other] , på linje { $line }
}
drawing-definitions = Den bruker korte navn for andre ting, og det forstår ikke alle nettlesere{ $line ->
    [0] { "" }
   *[other] , på linje { $line }
}
drawing-loop = En del av den inneholder seg selv{ $line ->
    [0] { "" }
   *[other] , på linje { $line }
}
drawing-too-deep = Den har svært mange deler inni hverandre{ $line ->
    [0] { "" }
   *[other] , på linje { $line }
}
drawing-too-much = Den har mer enn alle nettlesere kan vise raskt, som tekst, effekter, bilder eller svært mange former{ $line ->
    [0] { "" }
   *[other] , på linje { $line }
}
drawing-huge-effect = Den har en effekt som nettlesere ville vært trege med å vise{ $line ->
    [0] { "" }
   *[other] , på linje { $line }
}
drawing-advice-scripts = Vi lar være å ta med slikt for å holde de besøkende trygge. Lagre tegningen på nytt uten skript, eller spør den som laget den.
drawing-advice-external = Legg alt inn i tegningen, så virker det.
drawing-advice-text = Noen programmer skriver tekst slik. Gjør teksten om til former, og lagre på nytt, så virker det.
drawing-advice-embedded = Lagre det som er inni den, som PNG eller JPEG, eller la det være, så virker det.
drawing-advice-plain = Lagre den som ren SVG, uten ekstra ting for et tegneprogram, så virker det.
drawing-advice-simpler = Lagre den som PNG, så ser den lik ut.

# The library of pictures (record 0009).
menu-media = Medier
media-show = Vis
search-media = Søk i bilder
search-none = Ingen bilder passer.
uploaded-by = Lastet opp av
moving = Beveger seg
no-description = Uten beskrivelse
library-empty = Ingen bilder ennå
library-empty-more = Slipp noen her, eller velg dem.
space-used = Plass i bruk
space-of = { $used } av { $all } er brukt
space-taken = { $used } er brukt
files = { $count ->
    [one] 1 bilde
   *[other] { $count } bilder
}
trash-used-title = Noen av disse er i bruk
trash-used-text = Disse sidene viser en tom plass til du gjenoppretter dem. Du har 30 dager.
used-more = { $count ->
    [one] 1 til
   *[other] { $count } til
}
not-done = Det gikk ikke. Prøv igjen.

# Uploading.
upload = Last opp
uploading = Laster opp
drop-here = Slipp bilder her
drop-or-choose = eller velg filer
drop-now = Slipp for å laste opp
ways-file = Velg en fil
ways-camera = Ta et bilde
ways-album = Velg fra albumet
uploads-left = { $count ->
    [one] 1 bilde igjen
   *[other] { $count } bilder igjen
}
uploads-over = Ferdig
upload-progress = Framdrift for { $name }
upload-cancel = Avbryt { $name }
upload-cancel-all = Avbryt alle
upload-remove = Fjern { $name } fra listen
upload-of = { $done } av { $all } MB
upload-making = Lager størrelser til alle skjermer
upload-waiting = Venter i kø
upload-broke = Forbindelsen ble borte
upload-failed = Noe gikk galt her hos oss, og bildet er ikke lastet opp ennå. Prøv igjen.
picture-drawn = Noen nettlesere ville vist tegningen tregt eller annerledes, så vi lagret den som et skarpt bilde.
picture-made-smaller = Vi gjorde bildet mindre så det fikk plass: { $width } × { $height }.
upload-same = Finnes allerede, som «{ $name }»
upload-left-out = Vi utelot noe i tegningen, for eksempel en skrift. Se etter om den fortsatt ser riktig ut.
upload-files = Bilder du vil laste opp
upload-files-help = Du kan velge flere. Hvert kan ha { $most } MB, og alle sammen { $together } MB.
upload-too-much = Det er plass til { $most } MB om gangen, og disse filene har mer til sammen. Velg noen nå og resten etterpå.
upload-done = { $count ->
    [one] 1 bilde er lastet opp.
   *[other] { $count } bilder er lastet opp.
}

# One picture.
picture-about = Om bildet
picture-newer = Nyere bilde
picture-older = Eldre bilde
picture-stop = Stopp bevegelsen
picture-play = Spill av
description = Beskrivelse
description-help = Si hva det viser, for dem som ikke kan se det.
only-decoration = Bare pynt
caption = Bildetekst
pages-using = Brukt på
used-nowhere = Ingen sider ennå.
the-file = Filen
uploaded = Lastet opp
picture-written-by-ai = { $tool }, skrev det som beskriver dette bildet.
original = Original
dimensions = Størrelse i piksler
copies = { $count } størrelser til besøkende
copy-width = { $width } piksler bredt
copy-drawing = Besøkende får én kopi, som passer alle skjermer.
download = Last ned
download-original = Last ned originalen
hidden-data = { $what ->
    [place] Originalen sier hvor bildet er tatt
    [camera] Originalen sier hvilket kamera som tok bildet
   *[both] Originalen har sted og kameradata
}
hidden-data-more = Besøkende får det aldri.
replace = Bytt ut
replace-title = Bytt ut «{ $name }»
replace-text = { $count ->
    [0] Det gamle kan hentes tilbake i 30 dager.
    [one] Siden som bruker det, får det nye. Det gamle kan hentes tilbake i 30 dager.
   *[other] De { $count } sidene som bruker det, får det nye. Det gamle kan hentes tilbake i 30 dager.
}
replace-now = Nå
replace-new = Nytt
replaced = Bildet er byttet ut
replaced-text = Bildet er byttet ut. Du kan hente tilbake det gamle i 30 dager.
earlier-version = Tidligere versjon
earlier-replaced = Byttet ut
days-left = { $count ->
    [one] 1 dag igjen
   *[other] { $count } dager igjen
}
bring-back = Hent tilbake
brought-back = Den tidligere versjonen er tilbake.
picture-in-trash = { $days ->
    [one] Dette bildet er i papirkurven, og er borte for godt om 1 dag. Gjenopprett det for å bruke eller endre det.
   *[other] Dette bildet er i papirkurven, og er borte for godt om { $days } dager. Gjenopprett det for å bruke eller endre det.
}
picture-restored = Bildet er tilbake i biblioteket.
delete-picture-title = Slette «{ $name }» for godt?
delete-picture-text = Originalen og alle kopiene forsvinner, og ingen kan få dem tilbake.
picture-deleted = Bildet er slettet for godt.

# The trash.
media-trash = Bilder i papirkurven
trash-title = Legge «{ $name }» i papirkurven?
trash-text = Du kan gjenopprette det i 30 dager.
trash-text-used = { $count ->
    [one] Denne siden viser en tom plass til du gjenoppretter det. Du har 30 dager.
   *[other] Disse { $count } sidene viser en tom plass til du gjenoppretter det. Du har 30 dager.
}
trashed = { $count ->
    [one] Bildet er i papirkurven
   *[other] { $count } bilder er i papirkurven
}
restored-all = De er tilbake
trash-about = Etter 30 dager er et bilde borte for godt, med originalen og alle kopiene.
trash-used = { $count ->
    [one] 1 side mangler det
   *[other] { $count } sider mangler det
}
deleted = Slettet
restore-one = Gjenopprett { $name }
empty-trash = Tøm papirkurven
empty-trash-title = { $count ->
    [one] Slette 1 bilde for godt?
   *[other] Slette { $count } bilder for godt?
}
empty-trash-text = Originalene og alle kopiene forsvinner, og ingen kan få dem tilbake.
trash-is-empty = Papirkurven er tom.
delete-for-good = Slett for godt

# Bilder i innlegg og på sider.
menu-pictures = Bilder
picture = Bilde
picture-main = Hovedbilde
picture-tools = Det du kan gjøre med bildet
picture-move = Flytt: dra, eller bruk piltastene
picture-moved = Flyttet
picture-remove = Fjern bildet
picture-removed = Bildet er fjernet fra siden
picture-gone = «{ $name }» ligger i papirkurven. Besøkende ser ingenting her.
width-text = Like bredt som teksten
width-wide = Bredere enn teksten
description-hint = Hva viser det?
caption-hint = Skriv en bildetekst
ways-drop = Slipp eller lim inn et bilde
ways-library = Fra biblioteket
upload-new = Last opp et nytt
picker-title = Velg et bilde
picker-use = Bruk det
missing = { $count ->
    [0] Alle har en beskrivelse
    [one] 1 uten beskrivelse
   *[other] { $count } uten beskrivelse
}
when-shared = Når noen deler det
when-shared-more = Hovedbildet står også øverst, og i lister.
choose-picture = Velg et bilde
picture-on-top = Vis det øverst på siden også
picture-only-shared = Bare når den deles
picture-for-sharing = Bilde for deling
when-shared-page = Dette ser folk der noen deler en lenke til siden.
reminder-title = { $count ->
    [one] 1 bilde har ingen beskrivelse
   *[other] { $count } bilder har ingen beskrivelse
}
reminder-text = { $count ->
    [one] De som ikke kan se det, og søkemotorer, vet ikke hva det viser.
   *[other] De som ikke kan se dem, og søkemotorer, vet ikke hva de viser.
}
publish-without = Publiser likevel
picture-is-deleted = Bildet er slettet for godt. Besøkende ser ingenting her.
picture-replaced = Bildet er byttet her
picture-uploaded = Bildet er lastet opp
picture-not-uploaded = Et bilde er ikke lastet opp ennå. Prøv igjen, eller fjern det.
waiting-for-pictures = Dette fortsetter når bildene er lastet opp.
may-not-upload = Du kan bruke bildene i biblioteket, men ikke laste opp nye.
pictures-left-out-one = Et bilde ble utelatt, fordi det ligger på et annet nettsted. Lagre det på enheten din, og legg det til her.
pictures-left-out = { $count } bilder ble utelatt, fordi de ligger på et annet nettsted. Lagre dem på enheten din, og legg dem til her.
pictures-lost = Et bilde ble slettet for godt før siden ble lagret, så det er tatt bort her.
history-picture-width = Bredde
history-picture-changed = Et annet bilde
history-picture-unnamed = Et bilde som er slettet

## Nye versjoner (record 0012)
update-waiting = en ny versjon er ute
update-withdrawn-mark = denne versjonen er trukket tilbake
update-to = Oppdater til { $version }
update-back-to = Gå tilbake til { $version }
update-security = Retter et sikkerhetsproblem
update-by-itself = Dette er en liten oppdatering, så den installerer seg selv når det er stille: når ingen har endret noe på 15 minutter. Den venter høyst et døgn på det, og høyst en time hvis den retter et sikkerhetsproblem. Du kan også gjøre det nå.
update-stuck = Denne lille oppdateringen skulle ha installert seg selv, men det har ikke gått siden { $since }. Kanskje noen laster opp eller tar sikkerhetskopi hele tiden, eller den kan ikke lastes ned. Du kan installere den nå.
update-withdrawn = Vi har trukket tilbake Componentor { $version }
update-withdrawn-by-itself = Componentor { $newest } er uten dette. Den installerer seg selv innen omtrent en time, og du kan også gjøre det nå.
update-withdrawn-newer = Componentor { $newest } er uten dette. Oppdater så snart du kan.
update-withdrawn-back = Det finnes ikke en nyere versjon uten dette ennå. Du kan gå tilbake til { $version } lenger ned.
update-withdrawn-wait = Det finnes ikke en nyere versjon uten dette ennå. Nettstedet sier fra når den kommer.
update-behind = Componentor { $version } er ute, men dette nettstedet får ikke se den
update-behind-text = componentor.com kjenner til den, men den signerte listen som nettstedet får fra GitHub, har den ikke. Noe mellom serveren og GitHub kan holde listen tilbake. Spør den som driver serveren, eller last ned versjonen fra componentor.com.
update-gap-none = Nettstedet er oppe hele tiden.
update-gap-waits = Nettstedet er oppe hele tiden. Dette endrer databasen, så det kan ta litt lenger tid å lagre, og noen ganger må besøkende vente i noen sekunder.
update-gap-gone = Nettstedet er borte i noen sekunder, og det du skriver, blir tatt vare på.
update-if-it-fails = Hvis den nye versjonen ikke virker her, går nettstedet tilbake til denne av seg selv.
update-old-starter = Nettstedet er borte i noen sekunder hver gang, fordi programmet du starter det med, er fra før 0.3.0. Det oppdaterer aldri seg selv. Last ned den nyeste versjonen fra componentor.com én gang og start nettstedet med den. Fra da av er det oppe hele tiden.
update-newest-here = Dette er den nyeste versjonen
update-not-asked-yet = Har ikke hørt om nye versjoner ennå
update-none = Componentor { $version } er den nyeste versjonen.
update-not-heard = Vi fikk ikke hørt om nye versjoner. Prøv igjen senere.
update-not-now = Det går ikke akkurat nå. Se på siden igjen.
update-copy-first = Ta en kopi av databasen først, og si fra her at du har en.
update-copy-exists = Jeg har en kopi av databasen slik den er nå
update-copy-why = Dette kan endre databasen, og Componentor kan ikke kopiere denne typen database selv.
update-worked = Oppdatert fra { $from } til { $to }.
update-worked-by-itself = Oppdatert fra { $from } til { $to } av seg selv.
went-back = Gikk tilbake fra { $from } til { $to }.
update-failed = Componentor { $to } virket ikke her
going-back-failed = Kunne ikke gå tilbake til Componentor { $to }
update-as-before = Nettstedet kjører { $version } som før.
update-detail = Det programmet sa
update-why-download = Den kunne ikke lastes ned.
update-why-no-room = Det er ikke nok plass på disken.
update-why-wrong-file = Filen som kom, er ikke den vi har signert, så den ble kastet.
update-why-wrong-program = Programmet kan ikke kjøre her, eller er ikke det det skal være.
update-why-folder = Nettstedet kan ikke skrive i mappen sin for versjoner.
update-why-database = Databasen kunne ikke oppdateres.
update-why-ended = Den nye versjonen stanset rett etter at den startet.
update-why-silent = Den nye versjonen svarte ikke.
update-why-bad-answer = Den nye versjonen svarte med en feil.
update-why-changed = Programmet på disken mangler, eller noen har endret det.
update-why-interrupted = Den ble avbrutt tre ganger.
update-why-unsteady = Den virket først, og stanset så med en feil tre ganger. Det som ble skrevet i mellomtiden, er tatt vare på.
update-why-elsewhere = Den kunne ikke bruke databasen, adressen eller mappen sin her, og det kunne versjonen før. En liten oppdatering prøver igjen av seg selv, tidligst etter et døgn.
update-why-other-user = Nettstedet kjører som root, og andre kan endre programmet. Kjør det som brukeren som eier nettstedet.
update-why-withdrawn = Vi har trukket tilbake den versjonen.
update-why-other = Noe uventet skjedde.
update-step-fetching = Laster ned
update-step-checking = Sjekker at den er vår og kjører her
update-step-waiting = Gjør klart. Det som er i gang, blir ferdig først
update-step-changing = Bytter versjon
update-meanwhile = Denne siden følger med og åpnes igjen av seg selv.
update-back-text = Det du har skrevet siden, blir værende. Det som bare { $version } har plass til, legges til side i 30 dager og kommer tilbake når du oppdaterer igjen. Før versjon 1.0 kan vi ikke love at dette alltid virker, så ta en sikkerhetskopi først.
update-back-kept = Det du har skrevet siden, blir værende. Det som bare { $version } har plass til, blir også værende i databasen. { $before } viser det ikke, og det er der igjen når du oppdaterer. Det { $version } rettet, er ikke rettet lenger. Før versjon 1.0 kan vi ikke love at dette alltid virker, så ta en sikkerhetskopi først.
update-back-small = Det du har skrevet siden, blir værende. Databasen er den samme i begge versjonene. Det { $version } rettet, er ikke rettet lenger, og den installerer seg ikke selv igjen.
update-container = Dette nettstedet kjører i en container, som byttes ut i sin helhet. Den som driver serveren, gjør dette. Taggen { $minor } har alltid den nyeste lille oppdateringen av { $minor }.
update-container-help = Bruk samme volum, port og innstillinger som før i den siste linjen. Veiledningen har hele kommandoen.
update-unable-no-key = Dette programmet er bygget uten nøkkelen vår, så det kan ikke vite hvilke versjoner som er våre. Last ned nye versjoner fra componentor.com.
update-unable-no-folder = Serveren har egne innstillinger, og de sier ikke hvor nye versjoner skal ligge. Sett APP_BASE_PATH til en mappe som nettstedet kan skrive til, og start det på nytt. Eller last ned den nye versjonen fra componentor.com.
update-unable-not-writable = Nettstedet kan ikke skrive i mappen storage/programs. Gi brukeren som kjører nettstedet, lov til det. Eller last ned den nye versjonen fra componentor.com.
update-unable-no-locks = Disken som nettstedet ligger på, kan ikke låse filer, så det er ikke trygt å bytte versjon automatisk her. Last ned den nye versjonen fra componentor.com.
update-unable-no-build = Vi har ikke noe ferdig program for denne typen datamaskin. Den som bygget dette, kan bygge det nye.
update-unable-no-starter = Dette programmet er bygget for å arbeide med Componentor, så det oppdaterer ikke seg selv.
update-unable-other-user = Nettstedet kjører som root, men andre kan skrive i mappen dets, så det bytter ikke versjon selv. Kjør det som brukeren som eier mappen.
update-choices = Slik oppdateres nettstedet
update-asks = Spør etter nye versjoner
update-asks-help = Fire ganger i døgnet henter nettstedet en liten signert liste fra GitHub, der versjonene våre ligger. Det sier ingenting om nettstedet, men GitHub ser IP-adressen til serveren. Når det laster ned en versjon, ser GitHub også hvilken, og for hva slags datamaskin.
update-patches = Installer små oppdateringer automatisk
update-patches-help = De som retter feil og sikkerhetsproblemer, som fra 0.2.2 til 0.2.3. De endrer aldri databasen. Større versjoner venter alltid på deg.
update-heard = Spurte sist { $heard }. Listen er fra { $made }.
update-never-heard = Nettstedet har ikke spurt ennå. Det gjør det innen en time etter at det er satt opp.
update-look = Se etter nå
update-off-for-server = Dette er slått av for hele serveren, så nettstedet spør aldri.
update-host = Den som driver serveren, oppdaterer nettstedet for deg
update-host-text = Du trenger ikke å gjøre noe. Før hver nye versjon blir det laget en sikkerhetskopi av hele nettstedet, og hvis nettstedet ikke svarer etterpå, går det tilbake av seg selv.
update-setup = Små oppdateringer som retter feil, installerer seg selv. Du kan slå det av under Oppdateringer.

## Plugins (record 0018)
plugins-about = Utvidelser gir nettstedet flere muligheter. Hver av dem kjører atskilt fra resten av nettstedet, og får bare gjøre det som står her.
plugins-none = Ingen utvidelser ennå
plugins-none-text = Ingenting blir installert før du sier ja.
plugins-ours = Følger med Componentor
plugins-ours-text = Disse er våre, og er en del av programmet. De gjør ingenting før du har godkjent dem.
plugin-look-ours = Installer { $name }
plugin-follows = Versjon { $version } følger med denne versjonen av Componentor
plugin-follows-text = Se hva den vil gjøre, før du tar den i bruk.
plugins-off = Nettstedet kjører uten utvidelsene sine
plugins-off-text = Det ble startet med --without-plugins. Ingenting ved dem er endret, og de er tilbake når nettstedet startes uten det.
plugins-only-ours = De som driver denne serveren, har valgt at bare utvidelsene som følger med Componentor, kan brukes her.
plugins-as-before = Nettstedet er som det var før.
plugins-in-folder = I mappen for utvidelser
plugins-in-folder-text = Disse ligger på serveren og er ikke installert. De gjør ingenting før du har godkjent dem.
plugins-development = Dette er et nettsted under utvikling, så utvidelser som ingen har signert, kan også brukes.
plugins-removed = Fjernet
plugin-is-on = På
plugin-is-off = Av
plugin-is-paused = Satt på pause
plugin-version = Versjon { $version }
plugin-may = Hva den får gjøre
plugin-turn-on = Slå på
plugin-turn-off = Slå av
plugin-resume = La den fortsette
plugin-go-back = Gå tilbake til { $version }
plugin-bring-back = Hent tilbake
plugin-deleted-on = Den slettes for godt { $date }. Fram til da kan du hente den tilbake.
plugin-remove = Fjern
plugin-remove-text = { $name } stopper med en gang, og legges til side i 30 dager. Etter det slettes den, med alt du har latt den gjøre.
plugin-remove-help = Vil du bare at den skal stoppe, kan du slå den av. Da beholder den alt.
plugin-remove-it = Fjern { $name }
plugin-update = Versjon { $version } ligger i mappen for utvidelser
plugin-update-text = Se hva den vil gjøre, før du tar den i bruk.
plugin-look-update = Se den nye versjonen
plugin-look = Se hva den vil gjøre
plugin-add = Legg til en utvidelse
plugin-add-text = Bruk bare utvidelser fra folk du stoler på. Du ser hva den vil gjøre før den installeres.
plugin-file = Filen med utvidelsen
plugin-file-help = Den slutter på .tar.gz. Den som driver serveren, kan også legge utvidelsen i { $folder }.
plugin-no-file = Velg en fil først.
plugin-detail = Hva som gikk galt, helt nøyaktig
plugin-changing = Gjør klar { $name } { $version }
plugin-changing-text = Nettstedet er som det er til alt er klart. Denne siden følger med.
plugin-failed = { $name } { $version } kunne ikke tas i bruk
plugin-why-unsigned = Ingen som vi eller du stoler på, har signert den, og det er bare lov under utvikling.
plugin-why-only-ours = Denne serveren kjører bare utvidelsene som følger med Componentor.
plugin-why-package = Det som var tatt vare på av den, mangler, eller noen har endret det.
plugin-why-folder = Nettstedet kan ikke skrive i mappen sin for utvidelser.
plugin-why-start = Den kunne ikke startes.
plugin-why-elements = Det den har med til sider, kan ikke brukes.
plugin-why-example = Den startet, men klarte ikke sitt eget eksempel.
plugin-why-another-copy = Den virker her, men ikke på en annen kopi av nettstedet.
plugin-why-interrupted = Nettstedet ble stoppet mens den ble gjort klar.
plugin-why-gave-way = Noen slo av eller fjernet en utvidelse mens denne ble prøvd, og det går foran. Prøv igjen.
plugin-why-other = Noe uventet skjedde.
plugin-paused-title = På pause siden { $since }
plugin-paused-row = Den feilet { $times } ganger på rad.
plugin-paused-half = Den feilet { $failed } av de siste { $of } gangene.
plugin-paused-text = Derfor går nettstedet videre uten den. Se etter en ny versjon, eller la den fortsette hvis du tror det er rettet.
plugin-trouble = Den kjører ikke på denne serveren akkurat nå
plugin-trouble-text = Nettstedet virker uten den så lenge, og prøver igjen av seg selv.
plugin-holds-publish = Den må spørres før noe publiseres. Derfor kan ingenting publiseres før den virker igjen, eller du slår den av.
plugin-holds-trash = Den må spørres før noe flyttes til papirkurven. Derfor kan ingenting flyttes dit før den virker igjen, eller du slår den av.
plugin-late = { $count ->
    [one] Én ting klarte den ikke da det skjedde. Nettstedet prøver igjen i et døgn.
   *[other] { $count } ting klarte den ikke da det skjedde. Nettstedet prøver igjen i et døgn.
}
plugin-says-no = Utvidelsen «{ $plugin }» sier nei: { $why }
plugin-says-no-other = Dette endrer også «{ $title }», som er publisert på et annet språk, og det sier utvidelsen «{ $plugin }» nei til: { $why }
plugin-is-needed = Utvidelsen «{ $plugin }» holder orden på noe om dette, og er slått av. Ingenting ble endret. Slå den på først, eller be en administrator om å gjøre det. Kladder lagres som alltid.
plugin-silent = Utvidelsen «{ $plugin }» må spørres først, og den svarte ikke. Ingenting er endret. Prøv igjen, eller be en administrator se på den.
plugins-in-order = Hvem gjør hva, og i hvilken rekkefølge
plugins-in-order-text = Det én utvidelse har endret, går videre til den neste.
plugins-keys = Nøkler du stoler på
plugins-keys-text = Du har sagt at du stoler på dem som har disse nøklene, så utvidelsene deres kommer uten en ny advarsel.
plugin-key-since = Stolt på siden { $date }
plugin-key-used = Signert med den: { $plugins }
plugin-withdraw = Slutt å stole på den
plugin-withdraw-text = Alle utvidelser som er signert med «{ $name }», slås av i samme steg. De beholder alt, og kan bare slås på igjen når du stoler på nøkkelen igjen.
plugin-withdraw-it = Slutt å stole på «{ $name }»
plugin-key-gone = Av, fordi du ikke stoler på nøkkelen «{ $name }» lenger
plugin-key-gone-text = Den kan slås på igjen når noen har sett på den og stoler på nøkkelen.
plugin-look-again = Se på den igjen
plugin-walls = Hva som holder utvidelser inne
plugin-walls-text = Bryter en utvidelse seg ut av den første av disse, stopper de neste den likevel. Hvor mange det er, kommer an på serveren.
wall-seccomp = Den kan bare be systemet om de få tingene den trenger
wall-landlock = Den kan ikke åpne filer eller forbindelser
wall-no-new-code = Den kan ikke lage ny kode mens den kjører
wall-sandbox = Den kjører i en boks fra systemet, uten filer og nettverk
wall-limits = Den kan bare bruke en viss mengde minne og tid
wall-missing = Ikke på denne serveren.
plugin-refused-no-package = Dette er ikke en utvidelse. { $detail }
plugin-refused-too-large = Den er for stor til å være en utvidelse. { $detail }
plugin-refused-manifest = Noe er galt i dens plugin.json. { $detail }
plugin-refused-newer = Den trenger en nyere versjon av Componentor. { $detail }
plugin-refused-signature = Signaturen er feil, så noen kan ha endret den. Hent den på nytt fra den som laget den.
plugin-refused-unsigned = Ingen har signert den, så det er ikke mulig å vite hvem som laget den. Be den som laget den, om en signert.
plugin-refused-only-ours = Denne serveren kjører bare utvidelsene som følger med Componentor.
plugin-installed = { $name } er installert og på.
plugin-updated = { $name } er nå versjon { $version }.
plugin-on = { $name } er på.
plugin-off = { $name } er av.
plugin-went-back = { $name } er tilbake til versjon { $version }.
plugin-removed = { $name } er fjernet. Du kan hente den tilbake i 30 dager.
plugin-brought-back = { $name } er tilbake.
plugin-resumed = { $name } fortsetter.
plugin-key-withdrawn = Du stoler ikke på nøkkelen «{ $name }» lenger. Det som var signert med den, er av.
plugin-trust-first = Si først at du stoler på den som laget den.
plugin-without = Nettstedet kjører uten utvidelsene, så de kan ikke endres nå.
plugin-busy = En annen endring er i gang. Prøv igjen om litt.
plugin-not-now = Det kan ikke gjøres nå. Se på siden igjen.
plugin-settings = Innstillinger
plugin-settings-of = Innstillinger for { $name }
plugin-needs-settings = Den trenger innstillingene sine først
plugin-needs-settings-text = Den gjør ingenting før noen har fylt ut det den trenger.
plugin-remove-keeps = Den har { $size } MB som er dens egne, og de slettes sammen med den. Ta en kopi først hvis du kan få bruk for dem.
plugin-copy = Hent en kopi
plugin-copy-text = En fil med alt utvidelsen har lagret, uten hemmelighetene. Det kan være personopplysninger i den.
plugin-space = Det den har lagret
plugin-space-text = { $used } av { $limit } MB. Når det er fullt, kan ikke utvidelsen legge til mer, og ingenting går tapt.
plugin-nearly-full = { $name } har lite plass igjen
plugin-nearly-full-text = Når det er fullt, kan den ikke lagre mer, som nye svar eller bestillinger. Ingenting av det den har, går tapt.
plugin-give-space = Gi den mer plass
plugin-space-limit = Det meste den kan lagre, i MB
plugin-space-wrong = Skriv et antall megabyte, minst 1.
plugin-tools = Verktøy for KI
plugin-tools-text = KI-verktøy som folk har koblet til nettstedet, kan bruke dem du slår på her, hvis personen selv har lov til det. Det utvidelsen svarer, går til dem.
plugin-tool-changes = Endrer noe
plugin-why-tables = Tabellene kan ikke lages ved siden av dem den har fra før.
plugin-why-types = Nettstedet har noe annet med samme navn som en av innholdstypene, eller kan ikke ha et av feltene.
plugin-page-failed = Denne siden kan ikke vises akkurat nå
plugin-page-failed-text = Utvidelsen den er fra, svarte ikke som den skulle. Åpne siden igjen om en stund.
plugin-page-not-done = Utvidelsen fikk det ikke til. Kanskje er ingenting endret. Se på siden, og prøv igjen.
plugin-brings = Hva den legger til
plugin-brings-elements = { $count ->
    [one] Ett element til sidene dine
   *[other] { $count } elementer til sidene dine
}
plugin-brings-types = { $count ->
    [one] En innholdstype som folk her kan skrive i, med egne felter
   *[other] { $count } innholdstyper som folk her kan skrive i, med egne felter
}
plugin-brings-page = En side her i dashbordet
plugin-own-words = Utvidelsen kaller det
plugin-brings-forms = Den tar imot det besøkende sender i skjemaene
plugin-brings-call = Andre kan sende ting til { $address }
plugin-brings-call-with = Andre kan sende ting til { $address }. Den ser disse hodefeltene av dem: { $headers }
plugin-brings-tool = Et verktøy for KI som bare leser. Det er av til du slår det på
plugin-brings-tool-that-changes = Et verktøy for KI som endrer noe. Det er av til du slår det på
plugin-brings-resource = En adresse der programmer kan lese noe av den, for dem som har rett til det: { $address }
plugin-brings-resource-that-changes = En adresse der programmer kan lese og endre noe av den, for dem som har rett til det: { $address }
plugin-brings-open = En adresse der alle kan lese noe av den, også uten å logge inn: { $address }
plugin-brings-open-that-changes = En adresse der alle kan bruke den, også uten å logge inn: { $address }
plugin-brings-times = Ting den gjør av seg selv, også når ingen er her: { $count }
plugin-brings-offer = Noe andre utvidelser kan være med på
plugin-brings-answer = Får noe fra utvidelsen «{ $plugin }» og svarer på det
plugin-brings-telling = Forteller utvidelsen «{ $plugin }» noe
plugin-brings-hearing = Noe andre utvidelser kan fortelle den
plugin-brings-people = Den lagrer noe om personer, som du kan finne og slette
plugin-remove-used = Disse har noe fra den. Det forsvinner der, og det du har skrevet i det, blir stående:
plugin-remove-used-more = og { $count } til
plugin-calls = Adresse for andre
plugin-calls-text = Gi denne til tjenesten som sender noe til utvidelsen.
personal-data = Personopplysninger
personal-data-text = Finn det utvidelsene har om en person, gi det til personen, eller slett det.
personal-data-open = Let etter en person
personal-data-email = E-postadresse
personal-data-find = Let
personal-data-found = { $count ->
    [one] Utvidelsene har én ting om denne personen.
   *[other] Utvidelsene har { $count } ting om denne personen.
}
personal-data-none = Utvidelsene har ingenting om denne personen.
personal-data-user = { $name } er bruker på dette nettstedet
personal-data-other = Noen andre
personal-data-copy = Last det ned
personal-data-delete = Slett det
personal-data-delete-ask = Slette alt utvidelsene har om { $email }?
personal-data-delete-text = Det kan ikke angres. Noe må kanskje tas vare på, som kvitteringer. Last det ned først hvis du er usikker.
personal-data-deleted = { $count ->
    [0] Det var ingenting å slette.
    [one] Én ting er slettet.
   *[other] { $count } ting er slettet.
}
personal-data-more = Og { $count } til. Alt er med i filen.
left-in-plugins = Utvidelser har fortsatt noe om { $name }
left-in-plugins-text = { $plugins }. Det slettes ikke sammen med brukeren, for noe må kanskje tas vare på, som kvitteringer.
left-in-plugins-look = Se på det, eller slett det
settings-saved = Innstillingene er lagret.
setting-missing = Dette trengs.
setting-page-none = Ingen side
setting-page-no-pages = Det finnes ingen publiserte sider ennå
setting-page-off = Siden du valgte før, som besøkende ikke kan åpne nå
setting-not-a-choice = Velg en av disse.
setting-not-a-number = Skriv et helt tall.
setting-not-valid = Dette kan ikke brukes. Se etter tegn som ikke hører hjemme her.
setting-not-this-kind = Dette er en annen slags nøkkel enn den som trengs her. Se på hvordan den begynner.
setting-not-a-server = Skriv navnet på en server på internett, for eksempel mail.example.com.
setting-not-an-address = Skriv adresser som begynner med https:// og er på internett, med mellomrom mellom. Høyst 10.
setting-not-an-email = Skriv en e-postadresse, for eksempel ann@example.com.
setting-inside = Denne e-postserveren er i serverens eget nettverk. Den som driver serveren, kan tillate den.
setting-inside-how = Slik tillates den
setting-type-again = Skriv det på nytt. Det du skrev før, var for et annet sted.
setting-given-no = Den lagres kryptert, og ingen kan se den igjen.
setting-given-yes = Du har skrevet den før. La dette stå tomt for å beholde den.
setting-given-before = Den må skrives på nytt, fordi den var for et annet sted eller en annen nøkkel for nettstedet.
setting-goes-to = Den sendes bare til { $places }.
setting-forget = Glem det som er lagret
email-test = Prøv den
email-test-about = Send en e-post til deg selv for å se at det virker.
email-test-to = Send den til
email-test-send = Send en prøve
email-test-subject = En prøve fra { $site }
email-test-text = Denne e-posten viser at { $site } kan sende e-post. Du trenger ikke å gjøre noe.
email-test-sent = E-posten er sendt. Kommer den ikke fram, kan du se blant søppelposten.
email-test-not-yet = Det virket ikke ennå, og nettstedet prøver igjen av seg selv: { $why }
email-test-no = E-posten kan ikke sendes: { $why }
email-test-under-way = Den er fortsatt på vei ut. Se på denne siden igjen om litt.
email-test-not-ready = Fyll ut innstillingene og slå på utvidelsen først.
email-kind-test = En prøve
email-kind-invitation = En invitasjon
email-kind-plugin = Fra en utvidelse
email-from-site = Denne e-posten er fra { $site }.
email-from-plugin = Denne e-posten er fra utvidelsen «{ $plugin }» på { $site }.
emails-unsent = E-poster som ikke er sendt
emails-unsent-text = Nettstedet prøver igjen i tre dager. Så sletter det e-posten, og sier det her i 30 dager.
email-waiting = Prøvd { $count ->
    [one] én gang
   *[other] { $count } ganger
}. Neste gang: { $next }.
email-given-up = Gitt opp. Den er fra { $date }.
email-needs-a-person = Noe må endres i innstillingene eller hos leverandøren.
may-read-users = Se navnene og e-postadressene til brukerne
may-read-published = Lese det som er publisert: { $type }
may-network = Sende ting til { $type }, og få svar derfra
may-mail-server = Snakke med en e-postserver du skriver i innstillingene
may-write-entries = Lese og skrive alt dette for den som bruker utvidelsen, også kladder: { $type }
may-write-own-entries = Lese og skrive det som er i sine egne innholdstyper, også kladder, så langt den som bruker den har lov
may-read-secret = Se selve hemmeligheten du skriver i innstillingene, og ikke bare bruke den
may-read-visitor = Se hvem som er logget inn, når de bruker noe som utvidelsen har på nettstedet
may-remember-visitors = Kjenne igjen en besøkende som har gjort noe med den, for eksempel lagt noe i en handlekurv. Den bruker en informasjonskapsel, og får ikke vite hvem det er
may-email-people = Sende e-post til personer den har i denne tabellen sin
may-webhook = Sende ting til adresser du skriver i innstillingene
may-send-email = Sende e-post til en adresse du skriver i innstillingene
hook-the-title = Endre titler der besøkende ser dem
hook-the-excerpt = Endre de korte tekstene i lister og for søkemotorer
hook-the-content = Endre det som er på sidene besøkende ser
hook-document-title = Endre det nettlesere viser i fanen
hook-head-tags = Endre det søkemotorer og lenker til sidene dine sier
hook-pre-publish-post = Se det som er i ferd med å bli publisert, og stoppe det
hook-pre-trash-post = Se det som er på vei til papirkurven, og stoppe det
hook-save-post = Få vite når noe lagres
hook-publish-post = Få vite når noe publiseres
hook-unpublish-post = Få vite når noe tas av nettstedet
hook-trashed-post = Få vite når noe flyttes til papirkurven
hook-deleted-post = Få vite når noe slettes for godt
hook-send-email = Sende e-postene fra nettstedet, og se hva som står i dem, også lenker som slipper folk inn
may-sensitive = Dette handler om mennesker, så vær sikker på at du stoler på den.
may-new = Nytt
may-nothing = Den ber ikke om noe fra nettstedet. Den får bare det den blir spurt om.
signed-by-us = Følger med Componentor
signed-by-other = Signert med nøkkelen «{ $name }»
signed-by-nobody = Ikke signert av noen
review-install = Installere { $name }?
review-update = Ta i bruk { $name } { $version }?
review-version = Versjon
review-used = Du har { $version } nå.
review-older = Dette er en eldre versjon
review-older-text = Du har { $version } nå. Noe som er rettet der, kan fortsatt være feil i denne.
review-like = Dette er ikke den { $name } du har
review-like-text = Navnet er nesten likt. Denne heter «{ $slug }», og din heter «{ $other }». Gå bare videre hvis du vil ha begge.
review-like-ours = Dette er ikke { $name } som følger med Componentor
review-like-ours-text = Navnet er likt, eller nesten likt. Vår ligger på siden Utvidelser, og trenger ingen fil.
review-made-by = Laget av
review-may = Hva den vil gjøre
review-may-help = Den kan ikke gjøre noe annet, og når ikke filene på serveren.
review-stranger = Vi vet ikke hvem som har laget denne
review-stranger-text = Componentor har ikke sett på den. Gå bare videre hvis du vet hvor den kommer fra.
review-others = Noen andre har laget denne versjonen
review-others-text = Den er ikke signert av den som signerte den { $name } du har. Spør om det stemmer før du går videre.
review-fingerprint = Fingeravtrykket til nøkkelen «{ $name }». Den som laget den, kan si om det stemmer:
review-trust = Jeg stoler på den som har laget dette
review-if-it-fails = Den prøves først. Virker den ikke her, blir nettstedet som det er.
review-approve = Godkjenn og installer
review-approve-update = Godkjenn og oppdater

## Versjonen, og telling av installasjoner (record 0008, Decision 17)
version = Versjon
version-here = Dette nettstedet kjører Componentor { $version }.
whole-site = Din kopi
whole-site-text = Du kan få hele nettstedet som én fil og sette det opp på en annen server eller din egen datamaskin. Alle utgaver av Componentor kan hente det tilbake med kommandoen «restore». Nettstedet fortsetter som før.
whole-site-has = Filen har alt: det som ikke er publisert, alle bildene og e-postadressene til alle. Ta derfor like godt vare på den som på et passord. På en annen adresse virker ikke passnøkler, og heller ikke pålogging med en Componentor-konto. Et passord virker, og kommandoen «login» på serveren gir en lenke å logge på med.
whole-site-download = Last ned nettstedet
whole-site-takes = Filen lages mens du venter. Det kan ta noen minutter for et stort nettsted.
whole-site-now = Det lages en annen kopi akkurat nå. Prøv igjen om noen minutter.
whole-site-no-room = Filen trenger { $needs } på disken mens den lages, og så mye plass er det ikke. Slett bilder du ikke trenger, og tøm papirkurven, eller be den som tar seg av serveren, om en kopi.
whole-site-other = Databasen til dette nettstedet har sitt eget verktøy for kopier. Den som tar seg av serveren, kan bruke det, og kommandoen «backup» for bildene.
lost-title = Ingenting på dette nettstedet varer
lost-text = Nettstedet kjører i en container uten et volum, så alt på det er borte når containeren er det, for eksempel etter en oppgradering. Den som driver serveren, bør starte den med et volum på { $folder }.
newer-title = Componentor { $newest } er ute
newer-text = Dette nettstedet har { $version }.
newer-more = Se hva som er nytt
contact = Bruksdata
contact-why = Da vet vi hvor mange som bruker Componentor, og hvor mange som har en gammel versjon. Du får beskjed her når det finnes en nyere.
contact-allow = Del enkle bruksdata
contact-what = Hjelper oss å gjøre Componentor bedre. Aldri innholdet ditt eller noe om brukerne dine.
contact-more = Se hva som deles
contact-setup = Du kan endre dette i innstillingene når som helst.
contact-sent = Dette er alt som deles, en gang i døgnet:
contact-off-for-server = Dette er slått av for hele serveren, så ingenting sendes.
contact-on = Nettstedet deler enkle bruksdata nå.
contact-off = Nettstedet deler ingenting nå.
report = Melde fra om en feil
report-text = Kopier versjonen og det som har skjedd i det siste, og legg det ved når du melder fra. Det har ikke noe innhold, ingen navn og ingen adresser.
report-copy = Kopier den til en feilmelding
report-open = Se hva du kan kopiere
report-title = Til en feilmelding
report-about = Versjonen, hva slags database og datamaskin det er, og de siste { $count } hendelsene. Folk, verktøy og innlegg har numre i stedet for navn. Les gjennom det før du deler det.
report-label = Versjon og hendelser

# For den som åpner nettstedet på en annen adresse enn dets egen.
other-address-title = Dette nettstedet har en annen adresse
other-address-is = På maskinen det kjører på, åpner du det her:
other-address-change = Skal det virke på adressen du nettopp åpnet? Sett APP_URL til den adressen, og start nettstedet på nytt. APP_URL er en av innstillingene til nettstedet: i filen settings.env, eller i kommandoen som starter containeren.
other-address-none = Det er ikke noe nettsted på denne adressen
other-address-typo = Se etter en skrivefeil i adressen.
other-address-server = Er det du som driver serveren? Da må innstillingen APP_URL være adressen som folk åpner. Er det en proxy foran nettstedet, må den sende adressen videre. Loggen til nettstedet sier hva APP_URL er nå.

# Maler: toppen, bunnen og det andre som er rundt innholdet på sidene (record 0005, decision 22).
menu-templates = Maler
templates-text = En mal er det mange sider har felles. Du lager den på samme måte som en side, og besøkende ser den når du publiserer den.
template-header = Topp
template-header-text = Det som står øverst på hver side, som regel navnet på nettstedet og menyen.
template-footer = Bunn
template-footer-text = Det som står nederst på hver side, som regel en meny og hvordan man når dere.
template-usual = Besøkende ser den som alle nettsteder har fra starten.
template-usual-footer = Besøkende ser menyen som er valgt for bunnen, eller ingenting.
template-make-header = Lag din egen topp
template-make-footer = Lag din egen bunn
template-seen = Besøkende ser denne.
template-waits = Besøkende ser den når du publiserer den.
template-version-in = Lag den på { $language }
template-preview-note = Forhåndsvisning, med noe fra nettstedet som eksempel. Bare de som arbeider med nettstedet, ser dette.
template-status-draft = Besøkende ser den når du publiserer den.
template-status-published = Besøkende ser den der den brukes.
template-status-changed = Besøkende ser den der den brukes, uten de nyeste endringene.
template-replaces-title = Den tar plassen til «{ $name }»
template-replaces-text = Besøkende ser «{ $name }» nå. Når du publiserer denne, ser de denne i stedet. «{ $name }» blir ikke borte: ta denne av nettstedet, og den er tilbake.
template-stays = Blir stående øverst
template-stays-help = Besøkende har toppen med seg når de ruller nedover.
template-single = Rundt innholdet
template-single-text = Det som står rundt teksten i hvert innlegg eller på hver side: tittelen, datoen og mer å lese etterpå.
template-list = Nyeste innlegg
template-list-text = Listen over de nyeste innleggene dine. Den er forsiden til du velger en side til det. Da ligger den på /post.
template-not_found = Siden finnes ikke
template-not_found-text = Det besøkende ser når det ikke er noe på en adresse, som regel en vei videre.
template-make-single = Lag en mal
template-make-list = Lag din egen liste over innlegg
template-make-not_found = Lag din egen
template-make-another = Lag en til
template-for = For
template-for-all = Alt
template-where-all = Brukes på alle sider.
template-where-all-single = Brukes for alt som ikke har sin egen mal.
template-where-on = Brukes på: { $places }.
template-where-not = Ikke på: { $places }.
template-where-only-in = Bare på { $places }.
template-where-not-in = Ikke på { $places }.
template-nowhere = Besøkende ser ikke denne, fordi reglene utelater alle sider.
template-instead-exact = På { $places } ser de «{ $name }» i stedet, fordi den er laget for akkurat det.
template-instead-language = På { $places } ser de «{ $name }» i stedet, fordi den er laget for det språket.
template-instead-later = På { $places } ser de «{ $name }» i stedet, fordi den ble publisert senere.
template-replaces-some-title = På { $places } tar den plassen til «{ $name }»
template-replaces-some-text = Besøkende ser «{ $name }» der nå. Den blir værende på de andre sidene.
template-still-exact-title = På { $places } ser besøkende fortsatt «{ $name }»
template-still-exact-text = «{ $name }» er laget for akkurat det, så den går foran denne der.
template-still-language-title = På { $places } ser besøkende fortsatt «{ $name }»
template-still-language-text = «{ $name }» er laget for det språket, så den går foran denne der.
template-still-later-title = På { $places } ser besøkende fortsatt «{ $name }»
template-still-later-text = Begge er for de samme sidene, og «{ $name }» ble publisert senere. Vil du ha denne der, tar du den andre av nettstedet eller sier hvor hver av dem brukes.
template-no-content-title = Sidens eget innhold er ikke med
template-no-content-text = Besøkende ser ikke det som er skrevet på hver side. Legg til «Innholdet» der det skal stå.
template-table = Hva besøkende ser hvor
template-table-text = Av flere går den som er laget for akkurat den siden, først, så den for den typen side, og så den for alle. Av to like er det den som ble publisert sist.
template-table-page = Side
template-table-main = Innhold
template-table-usual = Som fra starten
place-site = Hele nettstedet
place-front = Forside
place-posts = Nyeste innlegg
place-not-found = Siden finnes ikke
place-entry = «{ $title }»
place-gone = En side som ikke er publisert
place-in = { $place }, på { $language }
template-where = Hvor den brukes
template-where-add = Legg til et sted
template-where-every-language = Brukes på alle språk.
place-one = Én side eller ett innlegg
place-left-out = ikke { $place }
examples-in-list = «{ $title }» er ikke publisert, fordi den fortsatt har tekster som bare er eksempler. Åpne den, og publiser den der.

# Menus (record 0013).
menu-menus = Menyer
menu-place-header = Topp
menu-place-footer = Bunn
menu-shows-pages = Sidene på nettstedet
menu-shows-nothing = Ingenting
menu-shows-same = Det samme som alle språk
menu-every-language = Alle språk
menus-text = Menyer er lenkene øverst og nederst på nettstedet ditt.
menus-where = Hvor de vises
menus-where-text = Det du velger her, vises med en gang.
menus-waits = { $name } er ikke publisert ennå, så besøkende ser den ikke her.
menus-all = Alle menyer
menus-none = Ingen menyer ennå
menus-none-text = Til du lager en, viser toppen sidene på nettstedet av seg selv.
menu-new = Ny meny
menu-new-name = Ny meny
menu-name = Navn
menu-name-help = Bare du og de andre som arbeider med nettstedet, ser det.
menu-from-pages = Start med sidene som nettstedet har
menu-make = Lag menyen
menu-shown-in = Vises i: { $places }
menu-shown-nowhere = Vises ikke noe sted ennå
menu-placed = Lagret. Besøkende ser det nå.
menu-placed-later = Lagret. Besøkende ser det når nettstedet har en publisert side eller et publisert innlegg.
menu-placed-waits = Lagret. Besøkende ser den der når menyen er publisert.
menu-items = Punkter
menu-items-help = Dra et punkt for å flytte det, og sidelengs for å legge det under et annet. Velg det for å endre det.
menu-empty = Legg til det første punktet
menu-empty-text = En side, et innlegg, forsiden eller en adresse.
menu-item-front = Forsiden
menu-item-address = Adresse
menu-item-page = Side
menu-item-post = Innlegg
menu-item-entry = Innhold
menu-item-not-published = Ikke publisert, så besøkende ser det ikke her.
menu-item-in-trash = Ligger i papirkurven, så besøkende ser det ikke her.
menu-item-deleted = Slettet, så besøkende ser det ikke her.
menu-item-missing = Finnes ikke på: { $languages }
menu-item-at = Nummer { $place } av { $of }
menu-item-at-under = Nummer { $place } av { $of } under { $under }
menu-move = Flytt { $name }
menu-step-up = Flytt opp
menu-step-down = Flytt ned
menu-step-in = Flytt inn
menu-step-out = Flytt ut
menu-remove = Fjern fra menyen
menu-edit = Rediger
menu-edit-item = Rediger { $name }
menu-edit-one = Rediger et punkt
menu-again-back = Tilbake til menyen
menu-open-item = Åpne
menu-more-about = Mer om { $name }
menu-item-name = Navn i menyen
menu-item-name-in = Navn på { $language }
menu-item-name-help = La det stå tomt for å følge tittelen.
menu-item-follows = Følger tittelen
menu-item-write = Skriv et annet
menu-item-follow = Bruk tittelen:
menu-item-goes = Adresse
menu-add = Legg til i menyen
menu-add-find = Søk, eller skriv en adresse
menu-add-find-help = Som example.com, en e-postadresse, tel: med et nummer, eller /kontakt.
menu-add-in = I menyen
menu-add-more = Det finnes flere. Søk for å finne dem.
menu-add-found-nothing = Fant ingenting.
leads-list = Forslag
leads-without-address = Det som ikke har noen adresse ennå, vises ikke. Det får en når det publiseres.
menu-add-address = Legg til adressen
menu-add-here = Legg til
menu-add-below = Legg til etter
menu-add-under = Legg til et underpunkt
menu-add-one = Legg til
menu-add-again = Legg til { $name } en gang til
menu-pick-first = Først i menyen
menu-pick-last = Sist i menyen
menu-pick-below = Etter { $name }
menu-pick-under = Under { $name }
menu-pick-other = Leder til
menu-pick-item = Velg hva { $name } leder til.
menu-pick-now = Leder hit nå
menu-pick-change = Endre
menu-pick-use = Bruk denne adressen
menu-pick-done = Ferdig
menu-added = { $name } er i menyen.
menu-removed = { $name } er fjernet fra menyen.
menu-copied = { $name } er duplisert.
menu-leads-now = { $name } leder et annet sted nå.
menu-copy = Dupliser
menu-copy-name = Kopi av { $name }
menu-copy-name-more = Kopi av { $name } ({ $number })
menu-copy-made = Dette er en kopi av { $name }. Den er et utkast, og vises ingen steder.
menu-lands-under = Under { $name }
menu-lands-top = På første nivå
menu-lands-nowhere = Det får ikke plass her: en meny har tre nivåer
menu-item-leads = Leder til
menu-address-wrong = Den adressen kan ikke brukes. Skriv et nettsted, en e-postadresse, et telefonnummer som begynner med tel:, eller en sti som /kontakt.
menu-address-needs-name = Skriv et navn også, så besøkende vet hvor lenken går.
menu-next-both = Besøkende ser ikke denne menyen ennå. Velg hvor den skal vises, og publiser den så.
menu-next-publish = Besøkende ser ikke denne menyen ennå. Publiser den når den er klar.
menu-state-changed = Besøkende ser denne menyen uten de nyeste endringene. Publiser den igjen når den er klar.
menu-next-place = Besøkende ser ikke denne menyen ennå. Velg hvor den skal vises.
menu-state-trash = Denne menyen ligger i papirkurven. Gjenopprett den for å endre den.
menu-show-in = Vis i: { $place }
menu-published-nowhere = Publisert.
menu-published = Publisert. Besøkende ser den nå.
menu-published-later = Publisert. Besøkende ser den når nettstedet har en publisert side eller et publisert innlegg.
menu-discarded = Endringene er borte. Menyen er slik besøkende ser den.
menu-trashed = Menyen ligger i papirkurven.
menu-restored = Menyen er tilbake.
menu-undone = Angret.
menu-deleted = Menyen er slettet.
menu-discard = Forkast endringene
menu-rename = Gi nytt navn
menu-last = Siste endring
menu-preview-in = Forhåndsvis på { $language }
menu-preview-note = Slik kommer menyen til å se ut. Besøkende ser den ikke ennå.
menu-preview-back = Tilbake til menyen
menu-history-create = Laget menyen
menu-history-change = Endret menyen
menu-history-publish = Publiserte menyen
menu-history-discard = Forkastet endringene
menu-history-trash = Flyttet menyen til papirkurven
menu-history-restore = Gjenopprettet menyen
menu-did-added = { $count } lagt til
menu-did-removed = { $count } fjernet
menu-did-moved = { $count } flyttet
menu-did-changed = { $count } endret
a-menu = Meny
menu-item-heading = Bare en overskrift
menu-heading-text = Den leder ingen steder. Den samler det som er under den.
menu-heading-name = Navn på overskriften
menu-heading-add = Legg til overskriften
menu-heading-alone = Ingenting er under den, så besøkende ser den ikke.
menu-heading-needs-name = Skriv et navn: en overskrift har ingen tittel å følge.
menu-item-about = Kort beskrivelse
menu-item-about-in = Kort beskrivelse på { $language }
menu-item-about-help = Vises under navnet i et bredt panel.
menu-item-icon = Ikon
menu-item-icon-only = Vis bare ikonet
menu-item-icon-only-help = Navnet leses fortsatt opp, og vises når noen peker på ikonet.
menu-item-picture = Bilde
menu-item-picture-help = Vises i et bredt panel.
menu-choose-icon = Velg et ikon
menu-choose-picture = Velg et bilde
menu-choose-icon-for = Ikonet til { $name }
menu-choose-picture-for = Bildet til { $name }
menu-find-icon = Søk etter et ikon
menu-find-picture = Søk etter et bilde
menu-chosen-now = Valgt
menu-no-icon = Ikke noe ikon
menu-no-picture = Ikke noe bilde
menu-no-pictures-yet = Det er ingen bilder ennå.
menu-upload-in = Last dem opp i
menu-drop-picture = eller slipp et her
menu-picture-in-trash = { $name } er i papirkurven, så besøkende ser det ikke
menu-picture-gone = Bildet er slettet
menu-opens = Slik åpnes det
menu-opens-help = For det du legger under. I et panel er hvert punkt under en kolonne, med sine egne punkter som lenker.
menu-opens-as-list = Som en liste
menu-opens-as-panel = Som et bredt panel
menu-opens-panel = Bredt panel
menu-new-tab = Åpne i en ny fane
menu-seen-by = Hvem ser det
menu-seen-everyone = Alle
menu-seen-signed-in = Bare innloggede
menu-seen-signed-out = Bare utloggede
menu-seen-roles = Valgte roller
menu-seen-help = Det som er under, skjules sammen med det. Dette skjuler lenken. Selve siden er åpen for alle som har adressen.
menu-only-roles = Bare { $roles }
menu-role-deleted = { $name } (slettet rolle)
menu-role-gone = En rolle er slettet: { $roles }
menu-role-gone-all = Rollen er slettet, så ingen ser det.
menu-roles-none = Velg minst én rolle, eller la andre se det.
menu-changed-now = { $name } er endret.
menu-again-theirs = Noen andre har også endret dette, og det de valgte, står: { $what }
menu-preview-as = Sett av
menu-who-signed-out = Utlogget
menu-who-signed-in = Innlogget
log-menu-create = Laget en meny:
log-menu-change = Endret en meny:
log-menu-publish = Publiserte en meny:
log-menu-discard = Forkastet endringene i en meny:
log-menu-trash = Flyttet en meny til papirkurven:
log-menu-restore = Gjenopprettet en meny:
log-menu-delete = Slettet en meny for godt:
log-menu-place = Valgte menyen for:
log-refused-use-menu = Fikk ikke lov til å se menyene
log-refused-change-menu = Fikk ikke lov til å endre en meny
log-refused-discard-menu = Fikk ikke lov til å forkaste endringene i en meny
log-refused-publish-menu = Fikk ikke lov til å publisere en meny eller velge hvor den vises
log-refused-trash-menu = Fikk ikke lov til å flytte en meny til papirkurven
log-refused-restore-menu = Fikk ikke lov til å gjenopprette en meny
log-refused-delete-menu = Fikk ikke lov til å slette en meny
log-refused-use-design = Fikk ikke lov til å se designet
log-refused-change-design = Fikk ikke lov til å endre designet
log-refused-write-css = Fikk ikke lov til å skrive CSS
log-refused-change-site-css = Fikk ikke lov til å endre CSS-en til nettstedet
log-refused-add-font = Fikk ikke lov til å legge til en skrift
log-refused-delete-font = Fikk ikke lov til å slette en skrift

# Building a page of elements (record 0005).
build-page = Bygg
build-title = Tittel
build-title-help = Den vises i nettleserfanen, i søkemotorer og i menyer. Uten tittel brukes den første overskriften på siden, og på forsiden navnet på nettstedet.
build-title-part = Navn
build-title-help-part = Bare de som lager nettstedet, ser det.
build-needs-title-part = Det trengs et navn med bokstaver eller tall før dette kan publiseres.
build-title-hint = Gi siden en tittel
build-canvas = Siden
build-side = Det siden er laget av
build-add = Legg til
build-tree = Oppbygning
build-search = Finn noe å legge til
build-search-none = Ingenting har det navnet.
build-ready-made = Ferdige seksjoner
build-add-here = Legg til her
build-widths = Vis siden som på
build-code = Kode
build-settings = Innstillinger
build-content = Innhold
build-style = Stil
build-motion = Bevegelse
build-advanced = Avansert
build-more = Mer om siden
build-close-sheet = Lukk
build-tools = Angre og gjør om
build-redo = Gjør om
build-start-title = Hvordan skal siden begynne?
build-start-text = Velg en, og bytt ut hvert eneste ord. Det kan komme mer etter den.
build-start-empty = Begynn med en tom seksjon
build-start-title-header = Hvordan skal toppen begynne?
build-start-title-footer = Hvordan skal bunnen begynne?
build-from = Fyll ut av seg selv
build-from-nothing = Ingenting, det skrives her
build-from-this = Denne siden
build-from-entry = Innlegget eller siden
build-from-each = Hvert av dem i listen
build-from-site = Nettstedet
build-from-fields = Felter i { $kind }
build-from-before = Foran
build-from-after = Etter
build-from-otherwise = Når det ikke finnes, vises dette
build-from-otherwise-this = Når det ikke finnes, brukes dette
build-from-none = Ingenting å vise her
build-from-tiles = Fylles ut av seg selv
build-from-entry-title = Tittel
build-from-entry-start = Begynnelsen av teksten
build-from-entry-date = Dato
build-from-entry-author = Forfatter
build-from-entry-picture = Hovedbilde
build-from-entry-link = Adressen til den
build-from-site-name = Navnet på nettstedet
build-from-site-home = Forside
build-from-row = Raden
build-from-part-link = { $name }: adressen
build-from-part-picture = { $name }: bildet
build-from-part-text = { $name }: teksten
build-from-part-label = { $name }, bare ved ja
build-from-part-group = { $name }: navnet på gruppen
build-from-row-title = Hva den heter
build-from-row-link = Adressen
build-from-row-picture = Bildet
build-from-row-kind = Hva slags rad det er
build-from-no-rows = Det er ingen liste å vise her ennå. Legg til et felt som er en liste i innholdstypen.
build-from-no-formatted = Det er ingen tekst med formatering å vise her. Legg til et slikt felt i innholdstypen.
build-choose-field = Velg et felt
build-with-fields = Med feltene i { $kind }
build-where-one = Én side eller ett innlegg
build-where-front = Forside
build-where-not-found = Siden finnes ikke
build-where-site = Alle sider
build-where-language = Alt på { $name }
build-where-does = På eller ikke på
build-where-what = Hvor
build-where-show = På
build-where-hide = Ikke på
build-where-remove = Fjern dette stedet
build-where-find = Tittelen på siden eller innlegget
build-where-find-help = Velg en som er publisert.
build-where-gone = En side som ikke er publisert
build-where-left-out = ikke { $where }
build-start-title-single = Hvordan skal innleggene og sidene dine se ut?
build-start-title-list = Hvordan skal de nyeste innleggene dine se ut?
build-start-title-not_found = Hva skal folk se når en side ikke finnes?
build-canvas-single = Det som er rundt innholdet
build-canvas-list = De nyeste innleggene
build-canvas-not_found = Siden for det som ikke finnes
build-start-text-part = Velg en. Du kan endre alt i den etterpå.
build-title-hint-part = Gi den et navn
build-about-part = Om denne malen
build-canvas-header = Toppen, med forsiden som eksempel under
build-canvas-footer = Bunnen, med forsiden som eksempel over
build-nothing-chosen = Trykk på noe på siden for å endre det, eller dra noe nytt inn på den.
build-needs-script = Å bygge en side krever JavaScript. Uten kan du lese siden og se historikken.
build-tree-empty = Siden er tom foreløpig.
build-out = Velg det den ligger i
build-up = Flytt opp
build-down = Flytt ned
build-copy = Lag en kopi
build-remove = Slett
build-bold = Fet
build-italic = Kursiv
build-link = Lenke
build-move = Flytt
build-unknown = Ukjent
build-unknown-help = Dette elementet kommer fra noe som ikke er på dette nettstedet nå. Det blir stående som det er.
build-plugin-off = Dette kommer fra utvidelsen «{ $plugin }», som er slått av. Besøkende ser det den viste sist hvis det fortsatt stemmer, eller bare det du har skrevet i den.
build-text-tools = Teksten
build-add-before = Legg til foran
build-add-after = Legg til etter
build-hint-heading = Overskrift
build-hint-paragraph = Skriv noe
build-hint-list-item = Et punkt
build-hint-button = Det som skjer når den trykkes
build-hint-link = Dit den fører
build-none = Ingen
build-as-it-is = Som den er
build-play = Spill av
build-motion-none = Ingen bevegelse
build-motion-usual = Som vanlig
build-motion-help = Besøkende som har bedt enheten sin om mindre bevegelse, ser siden uten. Det som er på skjermen når siden åpnes, er der med en gang.
build-motion-still = Enheten din er satt til mindre bevegelse, så ingenting beveger seg her. Besøkende som ikke har valgt det, ser bevegelsen.
build-own-value = Egen verdi
build-look-more = Mer
build-choose-picture = Velg et bilde
build-film-send = Send en video
build-film-choose = Velg fra biblioteket
build-film-none = Det bildet har ingen video. Send videoen her, så får det en.
build-film-on-its-way = Videoen er på vei. Du kan fortsette imens.
build-film-not-there = «{ $name }» er ikke på siden
build-film-unplayable = Denne nettleseren kan ikke spille av videoen, så da kan ikke andre det heller. Lagre den som MP4 med H.264, og prøv igjen.
build-fill-linear = Fra én farge til en annen
build-fill-glow = Et mykt skinn
build-fill-plain = Én farge
build-fill-none = Ingen
build-fill-own = Din egen, i flere lag
build-fill-nothing = Ingenting
build-fill-parts = Farger
build-fill-one = Farge
build-fill-other = Farge nummer to
build-fill-part = Prosent
build-fill-way = Retning
build-fill-angle = Retning i grader
build-fill-at = Hvor
build-fill-at-0 = Oppe
build-fill-at-1 = Oppe til venstre
build-fill-at-2 = Oppe til høyre
build-fill-at-3 = I midten
build-fill-at-4 = Nede til venstre
build-fill-at-5 = Nede
build-fill-at-6 = Nede til høyre
build-fill-size = Størrelse
build-fill-size-0 = Lite
build-fill-size-1 = Middels
build-fill-size-2 = Stort
build-fill-own-help = Lagene, med det øverste først
build-design-add = Legg til
build-design-add-color = En farge du lager selv
build-design-add-color-such = For eksempel: merkevare
build-design-add-radius = Et hjørne du lager selv
build-design-add-radius-such = For eksempel: kjemperund
build-take-away = Ta bort dette
build-looks-on = Det du velger her, gjelder
build-from-width = Kommer fra { $width }
build-is-in = Det den ligger i
build-find-icon = Søk etter et ikon
build-other-picture = Velg et annet bilde
build-picture-on-its-way = Bildet er på vei. Det er her om et øyeblikk.
build-picture-lost = Forbindelsen ble brutt før hele bildet var her. Prøv igjen.
build-lacks-name = Den har ingen ord ennå. De som lytter til siden, hører ikke hvor den fører.
build-lacks-description = Si med noen få ord hva det viser, for dem som ikke kan se det.
build-missing-one = Én ting mangler noen ord
build-missing-many = { $count } ting mangler noen ord
build-missing-text = Noen lytter til siden, eller kan ikke se bildene. Noen få ord fra deg hjelper dem. Du kan også publisere nå og legge dem til senere.
build-lacks-words = Dette er et eksempel. Skriv det som stemmer for nettstedet ditt.
build-examples-one = Én tekst er fortsatt et eksempel
build-examples-many = { $count } tekster er fortsatt eksempler
build-examples-text = De fulgte med designet, og ingen har endret dem. Besøkende leser dem som dine.
build-examples-write = Skriv min egen
build-examples-right = Den stemmer
build-examples-kept = Den er ikke lenger et eksempel
build-examples-none = Nå er alt deres eget
build-give-name = Gi den et navn
build-describe = Beskriv det
build-line = Linje { $line }:
build-code-text = Siden som kode
build-code-only = Bare det som er valgt
build-code-help = Siden følger det du skriver så snart det kan leses. Ctrl og mellomrom viser hva som kan komme.
build-code-choices = Det som kan komme
build-code-kept = Siden blir som den var til dette er riktig.
build-link-title = Hvor skal den føre?
build-link-help = En adresse på dette nettstedet, for eksempel /om-oss, eller et annet sted.
build-link-remove = Ingen lenke
build-video-title = Hvilken video?
build-video-help = Adressen til videoen hos YouTube eller Vimeo.
build-address = Adresse
build-address-wrong = Dette virker ikke som adresse her.
build-use = Bruk den
build-not-possible = Det går ikke an her.
build-not-moved = Ingenting ble flyttet.
build-moved = Flyttet: { $name }
build-added = Lagt til: { $name }
build-removed = Slettet: { $name }
build-copied = Kopiert
build-undone = Angret
build-redone = Gjort om igjen
build-undo-clashed = En annen har endret det samme etterpå, så det kan ikke angres.
build-is-first = Den er først allerede.
build-is-last = Den er sist allerede.
build-paste-wrong = Dette kan ikke leses som en del av en side.
build-published = Det er publisert. Nå kan alle se det.
build-publish-again = Noen har nettopp endret siden. Se på den en gang til, og publiser da.
build-publish-failed = Noe gikk galt på nettstedet, så siden er ikke publisert. Prøv igjen om en stund.
build-publish-offline = Nettstedet svarer ikke, så siden er ikke publisert. Prøv igjen når du er på nett.
build-publish-wait = Du har gjort mye på kort tid, så siden er ikke publisert ennå. Vent noen minutter, og prøv igjen.
build-publish-says-no = Utvidelsen «{ $plugin }» sier nei: { $why }
build-publish-silent = Utvidelsen «{ $plugin }» må spørres først, og den svarte ikke. Ingenting er publisert.
build-all-screens = Alle skjermer
build-looks-on-base = Det du velger her, gjelder for alle skjermer.
build-looks-on-tablet = Det du velger her, gjelder bare for nettbrett og mobil.
build-looks-on-phone = Det du velger her, gjelder bare for mobil.
build-has-its-own = { $width } har sin egen
build-not-all-saved = Ikke alt er lagret
build-waiting-show = Vis det
build-waiting-let-go = La det være
build-waiting-words = Ordene som ikke er på siden
build-copy-words = Kopier ordene
build-put-back = Sett det tilbake
build-not-put-back = Det er ikke plass til det på siden nå. Det er tatt vare på her.
build-put-elsewhere = En annen har endret siden, så noe du gjorde, er ikke akkurat der du satte det. Ingenting er borte.
build-field-wrong = «{ $field }» er ikke riktig ennå
build-field-wrong-text = Du skrev «{ $typed }» for { $name }. Det kan ikke brukes, så siden er som den var før.
build-words-held = De siste ordene dine er ikke lagret
build-words-too-long = Teksten har { $count } tegn, og ett element tar { $most }. Kort den ned, eller flytt en del av den til et annet element.
build-words-not-possible = Siden kan ikke ta imot denne teksten som den er. Den blir stående der du skrev den, til den er endret.
build-left-out = Det er tatt bort
build-understood = OK
build-words-removed = Du slettet det de sto i. Sett dem tilbake når du vil.
build-code-brought = Mer kode som ikke er ferdig
build-code-brought-text = Du skrev den i et annet vindu. Fortsett på den her, så venter koden du har åpen, i stedet.
build-code-go-on = Fortsett på den
build-taken-title = Noen har slettet det du arbeidet med
build-taken-text = Ordene dine er her. Skriv videre, og sett dem tilbake når du vil.
build-taken-element = Det er ikke på siden lenger. Du kan sette det tilbake slik du hadde laget det.
build-code-held = Koden din er ikke på siden ennå
build-code-held-text = Noe i den er ikke ferdig. Den er tatt vare på slik du skrev den, og siden er som den var før.
build-words-brought = Disse ordene er ikke på siden
build-words-brought-text = Du skrev dem her sist, og de ble aldri lagret.
build-pasted-title = Det du limte inn, er ikke på siden
build-pasted-text = Siden har ikke plass til alt. Her er det, så du kan bruke en del av det.
build-picture-in-library = Det bildet var til, er ikke på siden lenger. Bildet ligger i mediebiblioteket.
build-picture-not-there = { $name } er ikke på siden
build-sign-in-again = Logg inn igjen
build-signed-out-here = Du er logget ut. Logg inn i en ny fane, så fortsetter denne siden av seg selv. Det du har gjort, er tatt vare på i denne nettleseren.
build-overwritten-choice = Dere endret det samme
build-overwritten-choice-text = Valget ditt gjelder. { $name } hadde valgt dette:
build-overwritten-choice-own = Du endret det samme i to vinduer
build-overwritten-choice-own-text = Det du valgte i dette vinduet, gjelder. I det andre hadde du valgt dette:
build-value-empty = Ingenting
build-value-yes = Ja
build-value-no = Nei
build-not-with = Noe blir ikke med når du publiserer
build-not-with-text = Dette er ikke på siden ennå. Du kan publisere uten det nå. Det er tatt vare på her så lenge.
build-lifted = Løftet: { $name }. Pilene bærer det, Enter slipper det, og Escape lar det bli der det var.
build-lands-before = Foran { $name }
build-lands-in = Sist i { $name }
build-choose-first = Velg selve elementet først, med et klikk eller Escape. Da sletter denne tasten det.
build-color-page = Siden
build-color-surface = Flate
build-color-text = Tekst
build-color-soft = Dempet tekst
build-color-faint = Svak tekst
build-color-rule = Tynn strek
build-color-line = Strek
build-color-accent = Hovedfarge
build-color-on-accent = På hovedfargen
build-color-focus = Fokus
build-token-font-text = Som teksten
build-token-font-heading = Som overskriftene
build-token-shadow-s = Liten
build-token-shadow-m = Middels
build-token-shadow-l = Stor
build-rename = Gi nytt navn
build-name-of = Navn på: { $name }
build-hide = Skjul
build-show = Vis
build-hidden = Skjult
build-hidden-on = Skjult på: { $where }.
build-hidden-help = Skjult på alle skjermer. Besøkende ser det ikke.
build-now-hidden = Skjult: { $name }
build-now-shown = Vises igjen: { $name }
build-named = Navngitt stil
build-named-none = Ingen
build-named-nothing = Gi et utseende du liker et navn, og bruk det på alle sidene. Endre det ett sted, så følger alle med.
build-named-nothing-here = Nettstedet har ingen navngitte stiler for dette ennå.
build-named-update = Oppdater «{ $name }» med dette
build-named-make = Lag en ny
build-named-rename = Gi nytt navn
build-named-delete = Slett
build-named-make-title = Hva skal dette utseendet hete?
build-named-make-text = Den blir laget av hvordan dette ser ut nå, og kan velges for denne typen element på alle sidene: { $kind }.
build-named-make-yes = Lag den
build-named-made = «{ $name }» kan nå brukes på alle sidene.
build-named-update-title = Endre «{ $name }» overalt?
build-named-update-text = Alt som har denne stilen, får det nye utseendet med en gang, også på publiserte sider.
build-named-update-yes = Endre overalt
build-named-updated = «{ $name }» er endret på alle sidene.
build-named-rename-title = Hva skal stilen hete nå?
build-named-rename-yes = Gi nytt navn
build-named-delete-title = Slette «{ $name }»?
build-named-delete-text = Alt som har denne stilen, ser ut som det gjør uten den, også på publiserte sider.
build-named-deleted = «{ $name }» er slettet.
build-look-copy = Kopier utseendet
build-look-paste = Bruk utseendet du kopierte
build-look-pasted = Det har fått utseendet du kopierte.
build-look-nothing = Kopier et element først. Så kan utseendet brukes her.
build-design = Design
build-design-help = Farger, skrift og luft for hele nettstedet. Prøv deg fram her. Besøkende ser ingenting før du lagrer.
build-design-change = Endre designet på nettstedet
build-design-held = Du prøver ut et annet design
build-design-held-text = Bare du ser det. Når du lagrer, er det på alle sidene med en gang, også de publiserte.
build-design-save = Lagre for hele nettstedet
build-design-let-go = Tilbake til slik det var
build-design-saved = Hele nettstedet har det nye designet.
build-design-clash = Noen andre har nettopp endret det samme. Se på det en gang til, og lagre etterpå.
build-design-failed = Designet kunne ikke lagres akkurat nå. Prøv igjen.
build-design-wrong = Du skrev «{ $typed }». Det kan ikke brukes her, så det er som før.
build-design-as-from-start = Slik det var fra starten
build-design-hard-on-light = { $words } på { $on } kan være vanskelig å lese på lyse sider. Mer kontrast hjelper.
build-design-hard-on-dark = { $words } på { $on } kan være vanskelig å lese på mørke sider. Mer kontrast hjelper.
build-design-color = Farger
build-design-font = Skrift
build-design-size = Tekststørrelser
build-design-space = Luft
build-design-radius = Hjørner
build-design-shadow = Skygger
build-design-width = Bredde på innholdet
build-design-motion = Bevegelse
build-design-pages = Mellom sidene
build-design-pages-help = Det besøkende ser når de går fra én side til en annen. En nettleser som ikke kan vise det, åpner bare siden.
build-design-pages-none = Ingenting
build-design-pages-fade = Den ene siden toner over i den neste
build-design-pages-grow = Bildet vokser inn i den neste siden
build-design-speed = Hvor fort
build-design-speed-help = I tusendels sekunder, opptil 1500.
build-design-delay = Hvor lenge det venter først
build-design-delay-help = I tusendels sekunder, opptil 1000.
build-design-strength-help = 100 er som vanlig, og 0 er ingenting. Opptil 300.
build-design-light = På lyse sider
build-design-dark = På mørke sider
build-design-short-light = Lys
build-design-short-dark = Mørk
build-design-from = Minst
build-design-to = Størst
build-design-down = Ned
build-design-blur = Uskarphet
build-design-strength = Styrke
build-design-of-text = Tekst
build-design-of-heading = Overskrifter
build-design-font-sans = Ren
build-design-font-serif = Klassisk, med seriffer
build-design-font-system = Som på enheten til den som leser
build-design-font-mono = Like brede bokstaver
build-turn-round = Vis fra høyre til venstre
build-show-on = Vis siden som på: { $width }
build-find = Legg til, finn eller gjør noe
build-find-do = Gjør
build-find-here = På denne siden
build-find-pages = Andre sider
build-find-no-title = Uten tittel
build-write = Skriv i det
build-paste = Lim inn
build-keys-page = På siden
build-keys-text = Mens du skriver
build-keys-choose = Velg et annet element
build-keys-move = Flytt det opp eller ned
build-keys-in-out = Flytt det ut eller inn
build-keys-out = Velg det som er rundt
build-keys-find = Legg til, finn eller gjør noe
build-keys-save = Lagre nå
build-keys-done = Slutt å skrive
build-changed-by-ai = Et KI-verktøy har endret dette
build-kind = Type tekst
build-kind-text = Tekst
build-kind-heading = Overskrift
build-kind-list = Liste
build-kind-numbers = Nummerert liste
build-kind-quote = Sitat
build-kind-is = Det er nå: { $name }
build-point-in = Flytt inn
build-point-out = Flytt ut
build-pictures-left-out = Bilder på andre nettsteder ble ikke med. Last dem opp, eller velg dem i mediebiblioteket.
build-code-called = Navnet
build-code-named = En navngitt stil på nettstedet
build-code-motion = Hvordan det beveger seg
build-question-name = Navn
build-design-screen = Skjermer
build-design-screen-help = Hvor bredt et vindu er, i piksler, når det regnes som nettbrett eller mobil. Alle sider, menyer og bilder endrer seg der, og det gjør breddene her i byggeren også.
build-token-screen-tablet = Nettbrett under
build-token-screen-phone = Mobil under
build-token-pages-change = Når siden skifter
build-token-strength-little = Litt
build-token-strength-medium = Middels
build-token-strength-much = Mye
build-token-speed-quick = Fort
build-token-speed-calm = Rolig
build-token-speed-slow = Sakte
build-token-delay-none = Ikke i det hele tatt
build-token-delay-short = Et øyeblikk
build-token-delay-long = Litt lenger
build-token-width-text = Tekst
build-token-width-wide = Bred
build-token-radius-s = Små
build-token-radius-m = Middels
build-token-radius-l = Store
build-token-radius-full = Runde

# CSS and fonts
build-line-character = Linje { $line }, tegn { $character }:
build-css-for = Hva CSS-en gjelder
build-css-for-element-short = Det som er valgt
build-css-for-page-short = Denne siden
build-css-for-site-short = Hele nettstedet
build-css-for-element = For { $name } og det som er inni, og ikke noe annet på siden. & er selve elementet.
build-css-for-page = Bare for denne siden. Den publiseres sammen med siden.
build-css-for-site = For alle sidene. Bare du ser den til du lagrer for hele nettstedet.
build-css-help = Du ser det mens du skriver. Ctrl og mellomrom viser hva som kan komme, som fargene og skriftene på nettstedet.
build-css-kept = Det ser ut som før til dette er riktig. Det du skrev, er tatt vare på.
build-css-picture = Sett inn et bilde
build-css-close = Lukk CSS-en
build-css-element = Skriv CSS for dette elementet
build-css-element-change = Endre CSS-en for dette elementet
build-css-page = Skriv CSS for denne siden
build-css-page-help = For det valgene her ikke kan gjøre. Det gjelder bare denne siden.
build-css-site = Skriv CSS for hele nettstedet
build-css-site-help = For det valgene her ikke kan gjøre. Det gjelder alle sidene.
build-css-held = CSS-en din er ikke i bruk ennå
build-css-held-element = Noe i det du skrev for et element, er ikke ferdig. Det er tatt vare på slik du skrev det.
build-css-held-page = Noe i det du skrev for denne siden, er ikke ferdig. Det er tatt vare på slik du skrev det.
build-css-held-site = Noe i det du skrev for hele nettstedet, er ikke ferdig. Det er tatt vare på slik du skrev det.
build-css-taken = Elementet du skrev CSS for, er borte
build-css-taken-text = Her er det du skrev. Kopier det hvis du vil bruke det et annet sted.
build-css-brought = CSS som ikke er ferdig
build-css-brought-text = Den har ingen plass her nå. Kopier den hvis du vil bruke den.
build-css-left-out = CSS-en i det du kopierte, ble utelatt. Bare administratorer kan skrive CSS her.
build-class = Dine egne navn på det
build-class-help = Så CSS kan finne det, for eksempel: kort bred. I CSS-en skriver du .kort.
build-code-class = Dine egne navn, for CSS
build-code-css = CSS for dette elementet
build-fonts = Dine egne skrifter
build-fonts-add = Legg til skrifter
build-fonts-right = WOFF2, WOFF, TTF eller OTF. Pass på at du har rett til å bruke skriften på et nettsted.
build-fonts-came = På plass nå: { $names }. Velg den over, for overskrifter eller tekst.
build-font-on-its-way = { $name } er på vei.
build-font-failed = Det gikk ikke akkurat nå. Prøv igjen.
build-font-italic = kursiv
build-font-delete = Slett { $name }
build-font-delete-yes = Slett skriften
build-font-deleted = { $name } er slettet.
build-font-is-free = Ingenting på nettstedet bruker den.
build-font-is-used = Den er i bruk her: { $places }. Disse stedene får skriften som nettstedet hadde fra starten.
build-font-in-css = CSS-en for nettstedet
build-font-in-style = stilen «{ $name }»
build-font-in-more = { $count } til
css-of-site = CSS-en for hele nettstedet
font-not-one = Dette er ikke en skrift som et nettsted kan bruke. Velg en WOFF2-, WOFF-, TTF- eller OTF-fil.
font-collection = Denne filen har flere skrifter i seg. Legg til hver av dem som en egen fil.
font-old = Denne skriften er av en gammel type som nettlesere ikke lenger viser. Se etter den som WOFF2, TTF eller OTF.
font-broken = Noe i denne filen er ødelagt, så nettlesere kunne ikke vist den. Hent filen på nytt der du fant den.
font-empty = Det er ingen bokstaver i denne filen.
font-too-large = En skrift kan være på høyst 10 MB. Som WOFF2 er den mye mindre.

# Ikonsett
icons = Ikoner
icons-text = Ikonene du kan velge mellom til menyene og sidene. Du kan legge til egne sett, som SVG-filer eller som én ZIP-fil.
icons-ours = Innebygde ikoner
icons-ours-text = Alle nettsteder har disse.
icons-mine = Mine ikoner
icons-count = { $count ->
    [one] Ett ikon
   *[other] { $count } ikoner
}
icons-sets = Dine sett
icons-none = Ingen egne ikoner ennå
icons-none-text = Slipp SVG-filer eller en ZIP-fil her, eller velg dem.
icons-add = Legg til ikoner
icons-add-here = Legg til ikoner i dette settet
icons-files = SVG-filer eller en ZIP-fil
icons-files-help = En ZIP-fil blir et sett med samme navn. Ikonene heter det samme som filene. Én farge følger teksten rundt, og flere farger beholdes.
icons-files-help-set = Ikonene heter det samme som filene. Et ikon med samme navn som et som finnes her, tar plassen til det gamle, også der det vises.
icons-drop = Slipp SVG-filer eller en ZIP-fil hvor som helst i dette vinduet.
icons-reading = Leser ikonene…
icons-find = Søk i dette settet
icons-find-first = Det finnes flere. Søk for å finne de andre.
icons-empty = Dette settet har ingen ikoner.
icons-name = Navn på settet
icons-name-text = Gi settet et annet navn
icons-delete-set = Slett settet
icons-delete-one = Slett { $name }
icons-delete-title = Vil du slette «{ $name }»?
icons-delete-set-text = { $count ->
    [0] Settet slettes for godt.
    [one] Settet og ikonet i det slettes for godt.
   *[other] Settet og de { $count } ikonene i det slettes for godt.
}
icons-delete-text = Ikonet slettes for godt.
icons-used = Det brukes her:
icons-used-text = Der vises bare ordene ved siden av ikonet etterpå. Ingenting annet endres.
icons-used-now = Noen har begynt å bruke det. Se først hvor det brukes.
icons-deleted = «{ $name }» er slettet.
icons-renamed = Settet heter nå «{ $name }».
icons-new = { $count ->
    [one] Ett nytt ikon er i «{ $set }».
   *[other] { $count } nye ikoner er i «{ $set }».
}
icons-changed = { $count ->
    [one] Ett ikon i «{ $set }» er byttet ut med det nye.
   *[other] { $count } ikoner i «{ $set }» er byttet ut med de nye.
}
icons-same = { $count ->
    [one] Ett ikon var i «{ $set }» fra før.
   *[other] { $count } ikoner var i «{ $set }» fra før.
}
icons-too-much = Det er for mye på en gang. Send høyst { $files } filer og { $most } MB, i flere omganger hvis du har mer.
icons-and-more = og { $count } til
icons-out-not-an-svg = Utelatt fordi de ikke er SVG-filer som kan leses: { $names }.
icons-out-unsafe = Utelatt fordi de har et skript, en lenke eller noe annet som ikke er trygt: { $names }.
icons-out-picture = Utelatt fordi de har et foto eller et annet bilde inni seg: { $names }.
icons-out-text = Utelatt fordi de har tekst i seg. Gjør bokstavene om til former først: { $names }.
icons-out-unknown = Utelatt fordi de har en effekt eller et mønster som ikoner ikke kan ha: { $names }.
icons-out-too-much = Utelatt fordi de er for store eller for detaljerte til å være ikoner: { $names }.
icons-out-empty = Utelatt fordi det ikke er noe å se i dem: { $names }.
icons-out-other-file = Utelatt fordi bare SVG-filer kan være ikoner: { $names }.
icons-out-broken-zip = Denne ZIP-filen kan ikke leses. Lag den på nytt, eller send SVG-filene hver for seg: { $names }.
icons-out-too-many = Utelatt fordi det var for mange på en gang. Send disse i en ny omgang: { $names }.
icons-out-same-name = Utelatt fordi en annen fil har samme navn: { $names }.
icons-out-is-there = Utelatt fordi settet har andre ikoner med disse navnene: { $names }.
icons-out-no-room = Utelatt fordi settet er fullt: { $names }.
menu-icons-ours = Innebygde
menu-icons-import = Importer ikoner
menu-icons-drop = eller slipp SVG-filer eller en ZIP-fil her
menu-icons-manage = Alle ikonsett
menu-icon-gone = Ikonet er slettet
log-icon-create = Lagde et ikonsett:
log-icon-add = La til ikoner i et sett:
log-icon-rename = Ga et ikonsett et annet navn:
log-icon-delete = Slettet ikoner for godt:
log-refused-use-icon = Fikk ikke se ikonsettene
log-refused-add-icon = Fikk ikke legge til ikoner
log-refused-change-icon = Fikk ikke endre et ikonsett
log-refused-delete-icon = Fikk ikke slette ikoner

## The front page (record 0017)
front-page-text = Det besøkende får når de åpner adressen til nettstedet ditt.
front-page-shows = Forsiden viser
front-page-newest = De nyeste innleggene
front-page-newest-help = Den endrer seg av seg selv når du publiserer et innlegg.
front-page-a-page = En side
front-page-a-page-help = En side du har bygd. De nyeste innleggene får da sin egen adresse.
front-page-no-pages = Lag en side først. Da kan du velge den her.
front-page-which = Velg en side
front-page-choose = Velg hvilken side det skal være.
front-page-off = ikke publisert
front-page-now = Det besøkende ser nå
front-page-posts-at = De nyeste innleggene:
front-page-not-in = Siden er ikke publisert på dette språket.
front-page-is = Dette er forsiden
front-page-address-help = Forsiden har adressen til nettstedet, så her trenger du ikke å skrive noe.
front-page-waits = Forsiden er ikke publisert
front-page-waits-help = Besøkende ser de nyeste innleggene til denne siden er publisert.
front-page-use = Bruk som forside
front-page-use-help = Da ser besøkende denne siden på { $address }.
front-page-use-draft-help = Du kan velge den allerede nå. Besøkende ser den på { $address } når den er publisert.
front-page-posts = Vis de nyeste innleggene i stedet
front-page-delete = «{ $title }» er valgt som forside. Hvis du sletter den, viser forsiden fortsatt de nyeste innleggene.
front-offer-title = Skal «{ $title }» være forsiden?
front-offer-text = Nå ser besøkende de nyeste innleggene på { $address }.
front-offer-keep = Behold de nyeste innleggene
front-ask-unpublish = Ta forsiden av nettstedet?
front-ask-trash = Legge forsiden i papirkurven?
front-ask-front-page = Bytte forside?
front-ask-until = «{ $title }» er forsiden. Besøkende vil se de nyeste innleggene på { $address } til «{ $new }» er publisert der.
front-ask-text = «{ $title }» er forsiden. Besøkende vil se de nyeste innleggene på { $address } i stedet.
front-ask-again = Hvis du publiserer den igjen, er den forsiden igjen.
one-front-page = Dette er forsiden nå.
one-front-waits = Dette blir forsiden når den er publisert.
one-front-posts = Forsiden viser de nyeste innleggene nå.
log-change-front-page = Endret hva forsiden viser
log-refused-use-front-page = Fikk ikke lov til å se hva forsiden viser
log-refused-change-front-page = Fikk ikke lov til å velge forside

## Content types: what people can write, and the form that each has (record 0015)
menu-types = Innholdstyper
types-text = Det folk kan skrive på nettstedet ditt, og skjemaet de fyller ut for hver.
types-own = Dine egne
types-none = Er det noe mer å skrive om?
types-none-text = Lag en innholdstype for det nettstedet ditt har mange av, for eksempel oppskrifter, turer eller ansatte.
types-every-site = På alle nettsteder
types-every-site-text = Du kan legge til felt i disse også.
type-new = Ny innholdstype
type-ask-name = Hva kaller du dem?
type-ask-name-help = Navnet på flere av dem, for eksempel Oppskrifter eller Turer.
type-make = Lag den
type-needs-script = Denne siden trenger JavaScript. Slå det på i nettleseren.
type-no-name = Uten navn ennå
type-kinds = Felt
type-kinds-help = Dra et felt inn i skjemaet, eller trykk på det.
type-which = Hva skal fylles ut her?
type-form = Skjemaet
type-its-text = Tekst
type-every-has = Alle har en tittel og en tekst. Feltene dine kommer etter dem.
type-empty = Legg til det første feltet
type-empty-list = Legg felt her
type-add-field = Legg til et felt
type-add-kind = Legg til en radtype
type-new-kind = Ny type
type-add-above = Legg til over
type-add-below = Legg til under
type-add-above-of = Legg til et felt over { $name }
type-add-below-of = Legg til et felt under { $name }
type-open-field = Endre { $name } ({ $kind })
type-kind-of-row = Radtype
type-required-mark = Må fylles ut
type-when = Bare når { $field } er { $answers }
type-take-away = Ta bort
type-at = { $place } av { $of }
type-at-in = { $place } av { $of } i { $in }
type-moved = { $name }: { $where }
type-lands-first = Først
type-lands-after = Etter { $name }
type-lands-in = I { $name }: { $where }
type-lands-outside = Dra det inn i skjemaet
type-lands-deep = Det er for mange nivåer her
type-removed = { $name } er tatt bort.
type-removed-live = { $name } er ute av utkastet. Besøkende ser det til du publiserer, og det som er skrevet i det, blir tatt vare på.
type-someone-removed = Noen har tatt bort dette feltet.
type-field-gone = Dette feltet er borte
type-field-gone-text = Det er tatt bort. Historikken viser av hvem, og kan hente det tilbake.
type-not-saved = Det ble ikke lagret, fordi nettstedet ikke svarte.
type-overwrote = Noen andre hadde nettopp skrevet «{ $was }» der. Nå står ditt der.
type-overwrote-something = Noen andre hadde nettopp endret det. Nå gjelder ditt.
type-name-wrong = Det navnet kan ikke brukes. Bruk små bokstaver, tall og understrek, begynn med en bokstav, og velg et som ikke noe annet her har eller har hatt.

## The settings of a field
type-choose-one = Trykk på et felt i skjemaet for å endre det.
type-set-name = Navn
type-set-help = Hjelpetekst
type-set-help-help = Noen ord under feltet som sier hva man skal skrive.
type-set-required = Må fylles ut
type-set-required-help = Ingen kan publisere uten det.
type-more = Mer
type-set-kind = Type felt
type-choices = Valg
type-choice = Valg
type-choice-add = Legg til et valg
type-choice-remove = Ta bort { $name }
type-choices-help = Du kan lime inn en liste, med ett på hver linje.
type-only = Hva som kan velges
type-only-help = Uten noe avkrysset kan alle velges.
type-several = Flere kan velges
type-longest = Høyst så mange tegn
type-least = Minst
type-largest = Størst
type-whole = Bare hele tall
type-fewest-rows = Færrest rader
type-most-rows = Flest rader
type-most = Høyst så mange kan velges
type-add-label = Hva det står på knappen
type-add-label-help = Knappen som legger til en rad, for eksempel «Legg til et stopp».
type-default = Fylt ut fra start
type-default-help = Nye begynner med dette.
type-default-yes = På fra start
type-default-none = Ingenting
type-show = Vis det
type-show-always = Alltid
type-same = Likt på alle språk
type-same-help = For det som ikke blir oversatt, for eksempel en pris eller en dato.
type-main-picture = Bruk som hovedbilde
type-main-picture-help = Da vises det i lister og når noen deler siden.
type-is-main-picture = Dette er hovedbildet. Det vises i lister og når noen deler siden.
type-code-name = Navn i kode
type-code-name-help = For design og andre programmer. Det følger navnet til du skriver et annet.
type-code-name-live = For design og andre programmer. Det endres ikke, fordi det folk har skrevet, er lagret under det.
type-hierarchical = En kan ligge under en annen
type-hierarchical-help = For det som har deler, for eksempel land med byer.
type-only-inside = Vises bare inni andre sider
type-only-inside-help = De får ingen egen adresse. For det som hører hjemme i lister, for eksempel åpningstider eller logoer.
type-on-site = På nettstedet
type-site-no-design = Besøkende ser tittelen og teksten nå. Lag et design, så ser de feltene dine også.
type-site-has-design = Alle vises med dette designet. Et felt du legger til senere, er ikke med før du setter det inn der.
type-site-inside = De har ingen egne sider. Besøkende ser dem der en side lister dem opp.
type-site-change = Endre designet «{ $name }»
type-site-design = Lag et design med feltene
type-site-list = Lag en side som lister dem opp
type-site-listed = Åpne siden som lister dem opp
# The address of that page, such as all-trips. What the type itself is called is where each of them is.
type-list-address = alle { $name }
type-address = Adressene begynner med
type-from-plugins = Fra utvidelser
type-taken-away = Tatt bort
type-taken-away-help = Det folk har skrevet i disse, er tatt vare på, og er der igjen hvis du henter dem tilbake.
type-bring-back = Hent tilbake
type-lacks-label = Det trenger et navn.
type-lacks-fields = Det trenger et felt inni seg.
type-lacks-kinds = Det trenger en radtype.
type-lacks-choices = Det trenger noen valg.

## Publishing a content type, and the rest that is done to it
type-write-one = Skriv en
type-see-entries = Se det som er skrevet
type-not-ready = Ikke klar til å publiseres ennå
type-publish-loses = Noe forsvinner fra det som alt er skrevet
type-publish-loses-text = Ingenting blir slettet. Det blir tatt vare på, men ingen ser det med mindre du henter feltet tilbake.
type-loses-field = { $more ->
    [yes] Skrevet i { $count } av dem eller flere
   *[no] { $count ->
        [one] Skrevet i 1 av dem
       *[other] Skrevet i { $count } av dem
    }
}
type-loses-moved = { $more ->
    [yes] Skrevet i { $count } av dem eller flere. Det som er skrevet, flyttes ikke med
   *[no] { $count ->
        [one] Skrevet i 1 av dem. Det som er skrevet, flyttes ikke med
       *[other] Skrevet i { $count } av dem. Det som er skrevet, flyttes ikke med
    }
}
type-loses-choice = { $more ->
    [yes] Valgt i { $count } av dem eller flere
   *[no] { $count ->
        [one] Valgt i 1 av dem
       *[other] Valgt i { $count } av dem
    }
}
type-published = Publisert. Skjemaet er slik du laget det.
type-published-now = { $name } er publisert. Skjemaet er klart til å fylles ut.
type-discard-ask = Forkaste utkastet?
type-discard-text = Skjemaet blir som det som er publisert. Du kan angre det i historikken.
type-discarded = Utkastet er borte. Skjemaet er som det er publisert.
type-delete-text = Bare en innholdstype som ingenting er skrevet i, kan slettes. Skjemaet blir borte for godt.
type-deleted = Innholdstypen er slettet.
type-has-entries = Det er skrevet noe i den, kanskje også i papirkurven. Slett det først.
type-undone = Angret. Endringen er i utkastet.
type-did-added = la til { $fields }
type-did-removed = tok bort { $fields }
type-did-changed = endret { $fields }
type-did-moved = flyttet { $fields }
type-did-set-label = ga typen et annet navn
type-did-set-hierarchical = endret om én kan ligge under en annen
type-did-set-only-inside = endret om de har egne sider
history-create-type = Laget den
history-change-type = Endret utkastet
history-discard-type = Forkastet utkastet
history-publish-type = Publiserte

## What a field can be
kinds-write = Å skrive
kinds-choose = Å velge
kinds-media = Bilder
kinds-point = Fra nettstedet ditt
kinds-hold = For å samle felt
color-pick = velg en farge
color-wrong = Trykk på ruten for å velge en farge, eller skriv en slik: #c0392b.
kind-text = Kort tekst
kind-text-help = Én linje, for eksempel et navn
kind-lines = Lang tekst
kind-lines-help = Flere linjer, uten formatering
kind-rich = Formatert tekst
kind-rich-help = Med overskrifter, lister og lenker
kind-number = Tall
kind-number-help = For eksempel en pris eller en avstand
kind-date = Dato
kind-moment = Dato og tid
kind-link = Lenke
kind-link-help = En adresse og ordene for den
kind-color = Farge
kind-one = Én av flere
kind-one-help = En liste der man velger én
kind-several = Noen av flere
kind-several-help = Bokser å krysse av i
kind-yes = Ja eller nei
kind-image = Bilde
kind-gallery = Flere bilder
kind-file = Fil
kind-file-help = En fra biblioteket
kind-entries = Innlegg og sider
kind-entries-help = Eller andre du har laget
kind-people = Personer
kind-people-help = Som har en konto her
kind-terms = Kategorier og stikkord
kind-list = Liste
kind-list-help = Rader med de samme feltene, for eksempel dagene i en tur
kind-group = Gruppe
kind-group-help = Felt som hører sammen
kind-mixed = Blandet liste
kind-mixed-help = Rader av ulike typer

# What the site says to search engines (record 0016).
search-engines = Søkemotorer
search-engines-text = Søkemotorer og KI-verktøy finner sidene dine av seg selv. Her sier du hva nettstedet handler om.
search-about = Hva nettstedet handler om
search-about-in = Hva nettstedet handler om, på { $language }
search-about-help = En setning eller to. De vises sammen med forsiden i søkemotorer, og der noen deler en lenke til den.
search-hide-site = Hold hele nettstedet unna søkemotorer
search-hide-site-help = For et nettsted som ikke er klart. De som har adressen, ser det fortsatt. Søkemotorer kan trenge noen dager før de merker en endring.
search-looks = Slik kan det se ut
search-looks-help = Søkemotorer bestemmer selv hva de viser.
search-no-text = Ingen beskrivelse ennå.
search-lists = Det programmer leser
search-lists-text = Disse følger det du publiserer. Du trenger ikke å sette opp noe.
search-sitemap = Alle adresser, for søkemotorer
search-llms = Hva nettstedet er, og hva som finnes der, for KI-verktøy
search-robots = Hvor programmer kan gå
search-site-hidden-title = Nettstedet holdes unna søkemotorer
search-site-hidden-text = Hver side ber søkemotorer om å utelate den.
search-title = Tittel i søkemotorer
search-title-help = Bare hvis den skal være en annen enn tittelen på siden.
search-description = Beskrivelse i søkemotorer
search-description-help = Hva siden handler om, i en setning eller to. Ellers brukes starten av teksten.
search-picture = Bilde når det deles
search-picture-help = Ellers brukes hovedbildet.
search-hidden = Hold dette unna søkemotorer
search-hidden-help = Besøkende ser det fortsatt, og lenker til det virker.
search-is-hidden = Søkemotorer blir bedt om å utelate dette.
log-change-search-engines = Endret det søkemotorer får vite
log-refused-use-search-engines = Fikk ikke se det søkemotorer får vite
log-refused-change-search-engines = Fikk ikke endre det søkemotorer får vite
