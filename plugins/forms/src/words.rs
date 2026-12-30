//! What the plugin says itself, in the languages of the site.

/// All of it in one language.
#[derive(Debug)]
pub struct Words {
    pub thanks: &'static str,
    pub received: &'static str,
    pub not_yet: &'static str,
    pub go_back: &'static str,
    pub nothing: &'static str,
    pub question: &'static str,
    pub form: &'static str,
    pub new_answer: &'static str,
    // The page in the dashboard.
    pub all: &'static str,
    pub today: &'static str,
    pub from: &'static str,
    pub when: &'static str,
    pub page: &'static str,
    pub nobody: &'static str,
    pub none: &'static str,
    pub older: &'static str,
    pub back: &'static str,
    pub delete: &'static str,
    pub for_good: &'static str,
    pub deleted: &'static str,
    pub gone: &'static str,
    missing: [&'static str; 2],
    too_long: [&'static str; 2],
    not_like_that: [&'static str; 2],
}

static ENGLISH: Words = Words {
    thanks: "Thank you",
    received: "We have received it.",
    not_yet: "It isn’t sent yet",
    go_back: "Go back and look at this. What you have written is still there.",
    nothing: "Nothing is filled in.",
    question: "Question",
    form: "Form",
    new_answer: "New answer",
    all: "All answers",
    today: "In the last 24 hours",
    from: "From",
    when: "When",
    page: "Page",
    nobody: "Someone",
    none: "Nobody has answered yet. Put the element Form on a page, and the answers come here.",
    older: "Older answers",
    back: "All answers",
    delete: "Delete",
    for_good: "The answer is deleted for good.",
    deleted: "The answer is deleted.",
    gone: "The answer isn’t there any more.",
    missing: ["“", "” must be answered."],
    too_long: ["“", "” has too long an answer."],
    not_like_that: ["The answer to “", "” isn’t in the right form."],
};

static NORWEGIAN: Words = Words {
    thanks: "Takk",
    received: "Vi har fått det.",
    not_yet: "Det er ikke sendt ennå",
    go_back: "Gå tilbake og se på dette. Det du har skrevet, står der fortsatt.",
    nothing: "Ingenting er fylt ut.",
    question: "Spørsmål",
    form: "Skjema",
    new_answer: "Nytt svar",
    all: "Alle svar",
    today: "Det siste døgnet",
    from: "Fra",
    when: "Når",
    page: "Side",
    nobody: "Noen",
    none: "Ingen har svart ennå. Sett elementet Skjema på en side, så kommer svarene hit.",
    older: "Eldre svar",
    back: "Alle svar",
    delete: "Slett",
    for_good: "Svaret slettes for godt.",
    deleted: "Svaret er slettet.",
    gone: "Svaret finnes ikke lenger.",
    missing: ["«", "» må besvares."],
    too_long: ["«", "» har et for langt svar."],
    not_like_that: ["Svaret på «", "» har ikke riktig form."],
};

impl Words {
    pub fn of(language: &str) -> &'static Self {
        match language.split('-').next() {
            Some("nb" | "nn" | "no") => &NORWEGIAN,
            _ => &ENGLISH,
        }
    }

    pub fn missing(&self, label: &str) -> String {
        around(self.missing, label)
    }

    pub fn too_long(&self, label: &str) -> String {
        around(self.too_long, label)
    }

    pub fn not_like_that(&self, label: &str) -> String {
        around(self.not_like_that, label)
    }
}

fn around([before, after]: [&str; 2], label: &str) -> String {
    format!("{before}{label}{after}")
}
