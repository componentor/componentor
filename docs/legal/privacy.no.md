# Personvernerklæring

Gjelder fra {date}

[English version](privacy.md). Hvis de to versjonene er ulike, gjelder den norske for forbrukere i Norge.

Denne erklæringen gjelder nettstedet componentor.com og kontoer der, og det programvaren Componentor sender oss hvis du kjører den selv. Den forteller hva vi lagrer om deg, hvorfor, hvor lenge, og hva du kan gjøre med det.

**Kort fortalt**

- Du logger inn med Google, GitHub eller Apple. Vi lagrer navnet ditt, e-postadressen din og det vi trenger for å holde kontoen trygg.
- Vi selger ikke dataene dine, og vi viser ingen reklame.
- Google Analytics kjører bare hvis du sier ja, og aldri på innloggings- og kontosidene.
- Du kan når som helst laste ned dataene dine eller slette kontoen selv. Slettingen kan ta 7 dager.

## Hvem som har ansvaret

Siglar Development AS, org.nr. 912 000 621, Norge, bestemmer hvordan dataene dine brukes (er «behandlingsansvarlig»).

- E-post: post@siglar.no
- Post: Krabberødveien 47, 3960 Stathelle

## Hvis du kjører Componentor selv

Programvaren Componentor er noe annet enn denne tjenesten. Kjører du den på din egen server, blir dataene på nettstedet ditt hos deg. Vi får aldri innholdet ditt, adressen til eller navnet på nettstedet, hvem som bruker det eller hvordan det er satt opp, og ingen feilrapporter. Du har selv ansvaret for dataene på ditt eget nettsted.

Én gang om dagen forteller programvaren oss at installasjonen finnes, så vi kan telle hvor mange det er, og hvor mange som har en gammel versjon. Den sender et tilfeldig tall som bare er laget for dette, og versjonen sin. Den får tilbake nummeret på den nyeste versjonen. Du velger dette når du setter opp nettstedet, der det er på til du slår det av. Ingenting sendes før det. Du kan når som helst endre det i innstillingene, eller for hele serveren med `COMPONENTOR_CONTACT=off`.

Omtrent fire ganger i døgnet spør programvaren GitHub om en signert liste over versjonene våre, for å finne ut om det er kommet en ny. Forespørselen sier ingenting om deg eller nettstedet. Når den laster ned en ny versjon, står nummeret på versjonen og plattformen til serveren, for eksempel Linux på ARM, i adressen den spør etter. Som alle nettsteder du kobler deg til, ser GitHub IP-adressen til serveren. GitHub tilhører Microsoft og behandler dette etter [sin egen personvernerklæring](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement), [Apple](https://www.apple.com/legal/privacy/). Vi får ikke se hvem som har spurt, bare hvor mange ganger hver fil er lastet ned. Ingenting hentes før nettstedet er satt opp. Du kan slå det av i kontrollpanelet under Oppdateringer, eller for hele serveren med `COMPONENTOR_UPDATES=off`. Da hører du heller ikke om sikkerhetsrettelser.

## Hva vi lagrer, hvorfor og hvor lenge

### Når du bare besøker nettstedet

Uten konto, og så lenge du ikke sier ja til Google Analytics, lagrer appen vår ingenting om deg i databasen sin.

Som alle nettsteder får vårt IP-adressen din når nettleseren ber om en side. Det trenger adressen for å sende deg siden, men logger den ikke. For å finne feil logger webserveren tidspunktet, adressen til siden, om det gikk bra, hvor lang tid det tok og typen kryptering. De linjene inneholder ingen IP-adresse, navn eller konto-ID.

### Når du logger inn

| Hva | Hvorfor | Hvor lenge |
|---|---|---|
| Navnet ditt, slik Google, GitHub eller Apple oppgir det, eller slik du har rettet det. Oppgir de ikke noe navn, bruker vi brukernavnet ditt på GitHub eller første del av e-postadressen | For å vise hvem kontoen tilhører | Til kontoen slettes |
| E-postadressen din. Den du registrerte deg med, er kontaktadressen din til du endrer den | For å nå deg, og for å unngå to kontoer for samme person | Til kontoen slettes |
| For hver innlogging du kobler til: Google, GitHub eller Apple, den faste ID-en din der, e-postadressen der, om de har bekreftet den, og når du koblet den til | For å kjenne deg igjen når du logger inn | Til du kobler den fra eller kontoen slettes |
| Når kontoen ble opprettet, når du sist logget inn, og hvor mange ganger de andre nettleserne dine er logget ut | For å drive kontoen, for å avslutte gamle økter, og for å finne kontoer som ingen bruker | Til kontoen slettes |
| Hvis Apple sier fra om at innloggingen du hadde der, er slettet, og ingenting annet åpner kontoen: siden når | For å slette kontoen 30 dager senere | Til du får en annen vei inn eller kontoen slettes |
| Hvis noen ber om å få kontoen slettet: når den blir slettet | For at du skal ha 7 dager på å stanse det, hvis det ikke var deg | Til du beholder kontoen eller den slettes |
| Hvilken versjon av vilkårene du godtok, og når | For å kunne vise hva vi har avtalt | Til kontoen slettes |
| Hvilke av varslene våre du har lukket, og når | For ikke å vise dem på nytt | Til kontoen slettes |
| Øktene dine: hvilken innlogging du brukte, type nettleser og system (som «Firefox» og «Linux»), når økten startet og sist ble brukt, og det sidene må huske mens du bruker dem | For å holde deg innlogget | En økt tar slutt etter 24 timer uten bruk, og senest etter 14 dager. Da slettes den, vanligvis innen omtrent en time |

Hvis du begynner å logge inn, men ikke oppretter en konto, ligger det Google, GitHub eller Apple fortalte oss (navnet ditt, e-postadressen og ID-en der), kryptert i en økt av samme slag. Den slettes på samme måte. Det Apple sender oss på veien til den økten, ligger kryptert i opptil 10 minutter og slettes deretter, vanligvis innen omtrent en time.

**Kontoer som ikke brukes:** Har du ikke logget inn på 24 måneder, sletter vi kontoen. Vi sender deg en e-post 30 dager før. Vi gjør ikke dette så lenge du er den eneste eieren av en organisasjon med andre medlemmer.

### Når du beskytter kontoen

Alt dette er frivillig.

| Hva | Hvorfor | Hvor lenge |
|---|---|---|
| Passnøkler: den offentlige nøkkelen og tekniske opplysninger fra enheten, navnet du gir passnøkkelen, når du la den til og sist brukte den, og en teller for bruk. **Fingeravtrykket, ansiktet og PIN-koden din forlater aldri enheten** | For å logge deg inn, eller som et ekstra trinn | Til du fjerner den eller kontoen slettes |
| Når kontoen fikk sin første passnøkkel eller sitt første ekstra trinn | I 7 dager kan en innlogging som var koblet til fra før, angre det, hvis det ikke var deg | Til den siste passnøkkelen og det siste ekstra trinnet er borte, eller kontoen slettes |
| Totrinnsinnlogging: når du slo den på | For å be om det ekstra trinnet | Til du slår den av eller kontoen slettes |
| Autentiseringsapp: den delte hemmeligheten (kryptert), når du la den til og sist brukte den, og hvilken kode som ble brukt sist | For å kontrollere kodene dine | Til du fjerner den, slår av totrinnsinnlogging eller kontoen slettes |
| Gjenopprettingskoder: bare en omgjort form som vi ikke kan gjøre om til kodene igjen, og når hver av dem ble brukt | For å slippe deg inn hvis du mister enheten | Til du bytter dem ut, de ikke trengs lenger eller kontoen slettes |

Passnøkkelen eller autentiseringsappen kan vise e-postadressen din, slik at du kan skille kontoer fra hverandre. De som lager enheten eller appen, kan synkronisere den etter sine egne vilkår.

### Når du reserverer et navn til et nettsted

| Hva | Hvorfor | Hvor lenge |
|---|---|---|
| Navnet, hvilken konto som har det, når det ble reservert, og når det ble frigitt | For å holde av navnet til deg | Til 7 dager etter at det er frigitt. Har du klaget, til vi har svart hvis det er senere. Slettes kontoen, ligger navnet i 7 dager uten noe som viser hvem som hadde det |
| Hvis tegn på hamstring setter kontoen din på listen vår: hvilke tegn, tallene bak dem og når vi så dem, hva vi bestemte, og hvorfor | For at et menneske skal kunne se på det | Til 12 måneder etter at vi avsluttet saken, eller til kontoen slettes |
| Hvis vi gir deg en advarsel, eller fryser eller frigir et navn: navnene, grunnene våre, hvordan det gikk med e-posten til deg, når du så advarselen, svaret ditt, avgjørelsen, klagen din og svaret vårt, og de interne ID-ene til dem som bestemte | For å høre din side, for å svare på klagen din, og for å kunne løse en uenighet senere | Så lenge et navn er fryst eller en klage venter, og i 12 måneder etter den siste avgjørelsen. Slettes kontoen, slettes dette med en gang |
| Hvis noen klager på et navn: hvem de er og hvordan vi når dem, hva de skrev, og hva vi gjorde | For å undersøke saken og svare dem | 12 måneder etter at vi avsluttet saken, også hvis kontoen som hadde navnet, slettes |

Alle som er logget inn, kan se at et navn er opptatt, men ikke hvem som har det. Klager noen på navnet ditt, sier vi fra når vi gjør noe med det, men ikke hvem som klaget.

**Slik leter vi etter hamstring:** Én gang i døgnet ser appen vår etter kontoer som

- har mange navn
- har reservert mange navn på kort tid
- er opprettet fra samme IP-adresse som andre kontoer i løpet av noen dager, og har mange navn til sammen
- frigir de samme navnene og tar dem tilbake gang på gang

Vi bruker bare data som står i denne erklæringen. Appen lager en liste og gjør ikke noe mer. Et menneske ser på kontoen og bestemmer, og skal aldri gjøre noe bare fordi kontoer deler IP-adresse. Er du uenig, kan du svare på advarselen, klage eller protestere mot selve letingen (se «Rettighetene dine»).

### Når du bruker en organisasjon

I en organisasjon kan flere dele navn på nettsteder. Dette lagres når du oppretter en eller blir med i en.

| Hva | Hvorfor | Hvor lenge |
|---|---|---|
| Navnet på organisasjonen, når den ble opprettet, og om medlemmene må ha tofaktorinnlogging | For å drive organisasjonen | Til den slettes |
| At du er med i den, rollen din, og siden når | For å vite hva du kan gjøre der | Til du går ut eller blir fjernet, eller til organisasjonen eller kontoen din slettes |
| Invitasjonslenker: bare en omgjort form av lenken, rollen, hvem som laget den, og hvem som brukte den | For å slippe inn de rette, og for å vise eierne og administratorene hvem som kom inn | 7 dager etter at lenken ble laget. Deretter slettes den, vanligvis innen omtrent en time |
| Hvis vi hindrer en organisasjon i å reservere navn: grunnen, når det skjedde, klagen og svaret vårt, og de interne ID-ene til dem som skrev og bestemte | For å si hvorfor til eierne og administratorene, for å svare på klagen, og for å kunne løse en uenighet senere | Så lenge det varer, og i 12 måneder etter at vi opphever det. Slettes organisasjonen, slettes dette med en gang |
| Hvis alle eierne er sperret og vi spør medlemmene om å bli eier: når vi begynte å spørre, hvilken gruppe vi spør og fristen, og den interne ID-en til den hos oss som spurte | For å gi organisasjonen en eier, og for å spørre bare dem som var med da | Til en eier kan handle igjen, bare eiere er igjen, vi slutter å spørre, eller organisasjonen slettes |
| At du ble spurt og sa nei | For ikke å vente på svaret ditt | Like lenge, men bare til vi bestemmer oss for å slette organisasjonen, du går ut av den, eller kontoen din slettes |
| Hvilken dag vi sletter en organisasjon som ingen vil eie | For å si fra til medlemmene minst 30 dager før | Til en eier kan handle igjen, bare eiere er igjen, vi ombestemmer oss, eller organisasjonen slettes |

Det som står her om navnene dine, gjelder også for navnene til en organisasjon. Eierne og administratorene ser advarslene våre og kan svare på dem.

### Når vi sender deg e-post

Vi skriver bare om sikkerheten til kontoen din, om viktige endringer, og om en organisasjon du er med i, som trenger en eier eller blir slettet fordi ingen vil eie den.

| Hva | Hvorfor | Hvor lenge |
|---|---|---|
| E-poster som venter på å bli sendt | For å sende dem, og for å prøve igjen hvis det ikke går | Til de er sendt. Vi gir opp etter 3 dager |
| Hvilken adresse som fikk en e-post, hva slags e-post det var, og når, uten teksten | For å vite hvilken e-post det gjelder hvis vi får beskjed om at den ikke kom fram | 7 dager |
| En adresse som du eller noen andre har tatt bort fra kontoen | For å si deg hva som skjer en stund til, i tilfelle en tyv tok den bort | 30 dager |
| At en adresse ikke tar imot e-postene våre | For å slutte å skrive til den, og for å be deg om en annen | Til du sier at den virker, eller kontoen slettes |

### For å holde kontoene trygge

| Hva | Hvorfor | Hvor lenge |
|---|---|---|
| En sikkerhetslogg: hva som skjedde (som en innlogging, en ny passnøkkel eller et ekstra trinn som ikke gikk bra), når, med hvilken innlogging, og interne ID-er for kontoen og det som ble endret. Den inneholder ikke navnet ditt, e-postadressen din eller noe du skrev inn | For å oppdage misbruk, og for å vise deg endringer i kontoen | 12 måneder |
| IP-adressen for hver hendelse i den loggen | For å oppdage misbruk | 30 dager |
| Nylige forsøk på å logge inn eller bekrefte hvem du er, nylige endringer av navnet eller kontaktadressen, nylige søk etter og endringer av navn på nettsteder, og nylige nye organisasjoner og invitasjonslenker, laget eller åpnet, lagret under en omgjort form av IP-adressen eller konto-ID-en | For å hindre at noen gjetter seg fram eller overbelaster tjenesten | 24 timer. Deretter slettes de, vanligvis innen omtrent en time |
| Hvis vi sperrer kontoen din: grunnen, når vi sperret den og når vi opphevet sperringen, klagen din og svaret vårt, og de interne ID-ene til dem som bestemte | For å si deg hvorfor, for å svare på klagen din, og for å kunne løse en uenighet senere | Så lenge sperringen varer, og i 12 måneder etter at den er opphevet eller kontoen er slettet |
| Hvis en sperret konto slettes: en omgjort form av innloggingene. Den viser ikke hvem du er, og vi bruker den bare til å kjenne igjen de samme innloggingene | For å hindre at samme person kommer tilbake med dem | 12 måneder etter at kontoen er slettet |

Grensene virker automatisk: Etter for mange forsøk eller endringer må du vente. Kontoer som ikke brukes, slettes også automatisk, som beskrevet ovenfor. Vi tar ingen andre automatiske avgjørelser om deg.

### Når en installasjon av Componentor kontakter oss

| Hva | Hvorfor | Hvor lenge |
|---|---|---|
| Det tilfeldige tallet til installasjonen, versjonen, og den første og den siste dagen vi hørte fra den | For å telle installasjoner og versjoner | 90 dager etter at vi sist hørte fra den |
| Hvor mange installasjoner vi hørte fra hver dag, og hvor mange av dem for første gang. Ingen enkelt installasjon kan kjennes igjen i det | For å se hvordan antallet endrer seg | Vi beholder det |
| At noen kontaktet oss, lagret under en omgjort form av IP-adressen | For å hindre at noen finner på installasjoner eller overbelaster tjenesten | 24 timer. Deretter slettes det, vanligvis innen omtrent en time |

Som alt annet på internett kommer dette fra en IP-adresse. Vi trenger den for å svare, men lagrer den ikke. Vi vet ikke hvem som har installasjonen et tall hører til, og prøver ikke å finne det ut.

### Kopier og rester

- **Sikkerhetskopier:** Vi tar en sikkerhetskopi hver time, slik at vi kan rette opp tjenesten etter en feil. Vi beholder færre av de eldre, og ingen lenger enn 12 måneder. Data som er slettet, også IP-adresser, kan derfor ligge i en sikkerhetskopi i opptil 12 måneder. Vi bruker kopiene bare til å gjenopprette tjenesten. Må vi gjenopprette en, sletter vi på nytt de kontoene som ble slettet etter at den ble laget. Til det har vi en liste utenfor databasen med den interne ID-en til hver slettet konto og dagen, i 13 måneder.
- **Endringer i databasen:** Når vi endrer hvordan databasen er bygget opp, kan delene vi ikke lenger bruker, bli liggende i opptil 90 dager, slik at vi kan angre endringen. Så slettes de.

## Det rettslige grunnlaget

Personvernreglene (GDPR) krever et rettslig grunnlag for hver måte vi bruker dataene dine på.

| Bruk | Grunnlag |
|---|---|
| Kontoen, innloggingene og øktene dine, vilkårene du godtok, og passnøklene, autentiseringsappen og gjenopprettingskodene du velger å legge til | Vi trenger dataene for å gi deg tjenesten du ba om (GDPR artikkel 6 nr. 1 bokstav b, avtale) |
| Navnene du reserverer til nettsteder, og organisasjonene du er med i, med roller og invitasjoner | Vi trenger dataene for å gi deg tjenesten du ba om (artikkel 6 nr. 1 bokstav b, avtale) |
| Leting etter hamstring, advarsler og avgjørelser om navn med svar og klager, å hindre en organisasjon i å reservere navn, og klager fra andre | Vår og andres berettigede interesse i at navn er tilgjengelige og ikke misbrukes (artikkel 6 nr. 1 bokstav f) |
| Å spørre medlemmer om å bli eier når alle eierne er sperret, og å slette organisasjonen hvis ingen vil | Vår berettigede interesse i at organisasjoner har noen som kan handle for dem, og i at eiere som er sperret, kan slette kontoen sin (artikkel 6 nr. 1 bokstav f) |
| E-poster og varsler om kontoen og organisasjonene dine | Vår berettigede interesse i å holde deg informert og kontoen din trygg (artikkel 6 nr. 1 bokstav f) |
| Listen over slettede kontoer | Vår berettigede interesse i at data som er slettet, forblir slettet (artikkel 6 nr. 1 bokstav f) |
| Sikkerhetsloggen, IP-adresser og grensene for antall forsøk | Vår berettigede interesse i å beskytte kontoene og tjenesten mot misbruk (artikkel 6 nr. 1 bokstav f) |
| Sperringer med grunner, klager og svar, og de omgjorte innloggingene til en slettet konto som var sperret | Vår berettigede interesse i å beskytte tjenesten og dem som bruker den, mot misbruk (artikkel 6 nr. 1 bokstav f) |
| Sikkerhetskopier | Vår berettigede interesse i å kunne gjenopprette tjenesten (artikkel 6 nr. 1 bokstav f) |
| Sletting av kontoer som ikke brukes | Vår berettigede interesse i ikke å beholde data som ingen trenger (artikkel 6 nr. 1 bokstav f) |
| Telling av installasjoner av programvaren | Vår berettigede interesse i å vite hvor mange som bruker programvaren, og hvor mange som har en gammel versjon (artikkel 6 nr. 1 bokstav f). Du kan protestere ved å slå det av |
| Google Analytics | Samtykket ditt (artikkel 6 nr. 1 bokstav a). Du kan når som helst trekke det tilbake |

Du trenger ikke gi oss noen data. Men uten en innlogging hos Google, GitHub eller Apple med bekreftet e-postadresse kan vi ikke opprette en konto for deg.

## Innlogging med Google, GitHub og Apple

Når du trykker «Fortsett med Google», «Fortsett med GitHub» eller «Fortsett med Apple», kommer du til nettstedet deres. De får vite at du logger inn på Componentor, og behandler det etter sine egne personvernerklæringer: [Google](https://policies.google.com/privacy), [GitHub](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

- **Hos Google** ber vi om den grunnleggende profilen og e-postadressen din.
- **Hos GitHub** ber vi om å få lese e-postadressene dine, også dem som ikke er offentlige. Vi leser også den offentlige profilen din, som ikke krever noen tillatelse. Vi får ikke tilgang til privat kode.
- **Hos Apple** ber vi om navnet og e-postadressen din. Apple gir oss navnet bare første gang, og du kan endre det der. Du kan også skjule adressen. Da lager Apple en adresse for oss som videresender e-postene våre til deg.
- **Vi beholder** bare ID-en din der, navnet ditt, én e-postadresse og om den er bekreftet. Vi beholder ikke bildet ditt, resten av profilen eller tilgangsnøkkelen som Google, GitHub eller Apple gir oss under innloggingen.
- **Vi bruker det** bare til å logge deg inn, drive og beskytte kontoen din, og kontakte deg om den. Vi bruker det ikke til reklame, selger det ikke og gir det ikke til andre enn leverandørene som er nevnt nedenfor.

Du kan trekke tilbake tilgangen vår i innstillingene hos Google, GitHub eller Apple. Det sletter ikke Componentor-kontoen din.

**Apple sier fra til oss** når du trekker tilbake tilgangen vår, når du stopper eller starter videresendingen av en skjult adresse, og når du sletter Apple-kontoen din. Da logger vi deg ut der du logget inn med Apple, slutter eller begynner å skrive til adressen, eller kobler fra innloggingen. Hvis ingenting annet åpner Componentor-kontoen din da, skriver vi til adressene den har, og sletter den etter 30 dager. Vi tar vare på hvilke av disse meldingene som kom, og når, i 8 dager, slik at ingen teller to ganger. Hvis du kobler fra Apple eller sletter kontoen din her, tilbyr vi å avslutte tilgangen vår hos Apple også.

## Informasjonskapsler og lignende lagring

| Navn | Hva den gjør | Når den settes | Hvor lenge |
|---|---|---|---|
| `__Host-componentor_session` | Holder deg innlogget, og husker hvor du er i en innlogging. Nødvendig for kontoen | Når du begynner å logge inn, eller åpner en invitasjon som virker | 24 timer etter at du sist brukte nettstedet, og økten bak den i høyst 14 dager |
| `analytics-consent` (lagret i nettleseren, ikke en informasjonskapsel) | Husker om du svarte ja eller nei til Google Analytics, og når | Når du svarer | Svaret gjelder i 12 måneder. Så spør vi igjen. Det ligger i nettleseren til du svarer på nytt eller sletter nettleserdataene |
| `_ga` og `_ga_...` | Google Analytics bruker dem til å skille besøkende og besøk fra hverandre | Først når du har sagt ja | Opptil 2 år. Vi fjerner dem hvis du sier nei, eller hvis du kommer tilbake etter at svaret ditt har sluttet å gjelde |

**Google Analytics** viser oss hvilke sider som blir lest. Hvis du sier ja, får Google vite hvilke sider du åpner her, tekniske opplysninger om nettleseren og enheten din, og omtrent hvor du er. Google sier at de bruker IP-adressen din til å finne ut omtrent hvor du er, og til å stoppe søppeltrafikk, og at de deretter kaster den. Vi har slått av funksjonene for reklame. Google beholder data om enkeltbesøkende og enkeltbesøk i 2 måneder. Summer, som hvor ofte en side ble lest, beholdes lenger.

Hvis du sier nei, eller hvis nettleseren din sender signalet Global Privacy Control, lastes ingenting fra Google. Du kan når som helst endre svaret med «Cookie settings» nederst på forsiden. Endrer du det til nei, fjernes også informasjonskapslene til Google Analytics.

## Hvem andre som får data

- **De andre i organisasjonene dine.** Alle medlemmer ser navnet ditt, rollen din og siden når du har vært med. Eiere og administratorer ser også e-postadressen din, om du mangler tofaktorinnlogging som organisasjonen krever, og hvilken invitasjon du brukte.
- **Et driftsselskap i EU,** som lagrer krypterte kopier av sikkerhetskopiene for oss. Nettstedet og databasen driver vi selv, på egne servere i Norge.
- **Domeneshop AS** i Norge, som har e-postserverne som tar imot det du sender til kontaktadressen vår.
- **Twilio Ireland Limited,** en del av det amerikanske selskapet Twilio, som har tjenesten SendGrid, som sender e-postene våre til deg. De får e-postadressen din og det som står i e-posten. Twilio sier at de beholder teksten i opptil 3 dager, adressen din i opptil 37 dager, tilfeldige stikkprøver av e-poster i 7 dager og opplysninger om hva som er sendt, i opptil ett år. De bruker også noe av dette til egne formål, som å stoppe misbruk og forbedre tjenestene sine. Hvis en e-post til deg ikke kan leveres, eller du merker en som søppelpost, beholder de adressen din på en liste, slik at det ikke sendes mer dit. Alle nettstedene vi driver, deler den listen, og adressen din står der til vi fjerner den. Skriv til oss hvis du vil det. Vi har slått av sporing av hva du åpner og klikker på.
- **Google,** for Google Analytics, bare hvis du har sagt ja.
- **Google, GitHub eller Apple,** når du bruker dem til å logge inn, som beskrevet ovenfor.
- **Myndigheter,** hvis loven krever det av oss.

**Utenfor EØS:** Google og GitHub er amerikanske selskaper og kan behandle data i USA. Begge sier at de er sertifisert under EU-U.S. Data Privacy Framework, som EU-kommisjonen har godkjent som god nok beskyttelse. Apple er også amerikansk. Selskapet deres i Irland har ansvaret for data om folk i EØS, og Apple sier at EUs standard personvernbestemmelser beskytter det som sendes ut av EØS. Twilio er også amerikansk. Avtalen vår med dem har EUs standard personvernbestemmelser, som beskytter data som sendes ut av EØS. Serverne og sikkerhetskopiene våre er i EØS.

## Hvordan vi beskytter dataene dine

- Det finnes ingen passord å stjele fra oss.
- Trafikken til og fra nettstedet er kryptert.
- Innloggingsnøkler og gjenopprettingskoder lagrer vi bare i omgjort form. Hemmelighetene til autentiseringsapper og innholdet i øktene er kryptert.
- Kontosidene laster ingenting fra andre selskaper.

Ingen systemer er helt trygge. Hvis et sikkerhetsbrudd gir høy risiko for deg, sier vi fra til deg, slik loven krever.

## Rettighetene dine

På kontosiden kan du:

- **laste ned** dataene dine i en fil du kan ta med deg
- **rette** navnet ditt, og velge hvilken av de bekreftede e-postadressene dine som er kontaktadressen
- **slette** kontoen

Du kan også be oss gjøre dette for deg, vise deg alt vi har om deg, rette noe annet eller begrense hvordan vi bruker dataene dine.

**Du kan protestere** mot det vi gjør på grunnlag av våre berettigede interesser, som står i tabellen ovenfor. Da slutter vi, med mindre vi har tvingende grunner til å fortsette.

Skriv til post@siglar.no. Det er gratis, og vi svarer innen én måned. I kompliserte saker gir loven oss to måneder til, og da sier vi hvorfor. Vi kan be deg logge inn, eller vise på en annen måte at kontoen er din.

**Når du sletter kontoen,** skjer det med en gang hvis kontoen har hatt en passnøkkel eller et ekstra trinn i mer enn 7 dager, og du bekrefter med det. Ellers skjer det 7 dager etter at du ber om det, vanligvis innen omtrent en time etter det tidspunktet. Slik kan ingen slette den med en stjålet innlogging. Fram til da har vi dataene dine som før, og alle som er logget inn på kontoen, kan beholde den.

**Er du den eneste eieren av en organisasjon med andre medlemmer,** må du først gjøre noen andre til eier eller slette organisasjonen. Kan du ikke det fordi kontoen din er sperret, kan vi spørre de andre medlemmene om å bli eier. Hvis ingen vil, kan vi slette organisasjonen etter å ha sagt fra til dem minst 30 dager før. Vi sletter den ikke mens du venter på svar på en klage. Når den er slettet, kan du slette kontoen din. Skriv til oss hvis du vil at vi skal begynne.

**Når kontoen er slettet,** er navnet, e-postadressene, innloggingene, passnøklene, hemmeligheten til autentiseringsappen, gjenopprettingskodene, øktene, opplysningen om vilkårene du godtok, og vurderinger og avgjørelser om navnene dine borte. Navnene du har reservert, frigis. Du forsvinner fra organisasjonene dine, men navnene som tilhører dem, blir der. En organisasjon uten andre medlemmer slettes også. Adressene beholder vi bare til en siste e-post til dem er sendt, og i høyst omtrent 3 dager. Oppføringene i sikkerhetsloggen ligger under den interne ID-en til de er for gamle, og sikkerhetskopier beholdes som beskrevet ovenfor. Var kontoen sperret, beholder vi også sperringen og en omgjort form av innloggingene, som beskrevet ovenfor.

**Er du ikke fornøyd,** ber vi deg si fra til oss først, slik at vi kan rette det opp. Du kan alltid klage til [Datatilsynet](https://www.datatilsynet.no/), postboks 458 Sentrum, 0105 Oslo. Bor du i et annet EØS-land, kan du klage til myndigheten der.

## Alder

Du må ha fylt 18 år for å ha en konto. Du kan besøke nettstedet, og kjøre programvaren selv, uansett alder.

## Endringer

Hvis vi endrer erklæringen, gjør vi det her, med ny dato. Betyr en endring noe for deg, sier vi fra minst 30 dager før, på e-post og med et varsel i kontoen din. Vil vi bruke data fra Google, GitHub eller Apple på en ny måte, spør vi deg først.
