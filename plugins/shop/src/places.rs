//! The countries that the shop knows, with their names and what the usual tax on what is sold there is.

/// A country, by its code in ISO 3166.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Country {
    pub code: &'static str,
    en: &'static str,
    nb: &'static str,
    /// The usual rate, in thousandths of a percent. 0 where there's no rate for the whole country.
    pub usual_tax: i64,
}

const fn country(code: &'static str, en: &'static str, nb: &'static str, usual_tax: i64) -> Country {
    Country {
        code,
        en,
        nb,
        usual_tax,
    }
}

/// In the order of the alphabet, in English.
pub const COUNTRIES: &[Country] = &[
    country("AU", "Australia", "Australia", 10_000),
    country("AT", "Austria", "Østerrike", 20_000),
    country("BE", "Belgium", "Belgia", 21_000),
    country("BG", "Bulgaria", "Bulgaria", 20_000),
    country("CA", "Canada", "Canada", 0),
    country("HR", "Croatia", "Kroatia", 25_000),
    country("CY", "Cyprus", "Kypros", 19_000),
    country("CZ", "Czechia", "Tsjekkia", 21_000),
    country("DK", "Denmark", "Danmark", 25_000),
    country("EE", "Estonia", "Estland", 24_000),
    country("FI", "Finland", "Finland", 25_500),
    country("FR", "France", "Frankrike", 20_000),
    country("DE", "Germany", "Tyskland", 19_000),
    country("GR", "Greece", "Hellas", 24_000),
    country("HU", "Hungary", "Ungarn", 27_000),
    country("IS", "Iceland", "Island", 24_000),
    country("IE", "Ireland", "Irland", 23_000),
    country("IT", "Italy", "Italia", 22_000),
    country("JP", "Japan", "Japan", 10_000),
    country("LV", "Latvia", "Latvia", 21_000),
    country("LT", "Lithuania", "Litauen", 21_000),
    country("LU", "Luxembourg", "Luxembourg", 17_000),
    country("MT", "Malta", "Malta", 18_000),
    country("NL", "Netherlands", "Nederland", 21_000),
    country("NZ", "New Zealand", "New Zealand", 15_000),
    country("NO", "Norway", "Norge", 25_000),
    country("PL", "Poland", "Polen", 23_000),
    country("PT", "Portugal", "Portugal", 23_000),
    country("RO", "Romania", "Romania", 21_000),
    country("SK", "Slovakia", "Slovakia", 23_000),
    country("SI", "Slovenia", "Slovenia", 22_000),
    country("ES", "Spain", "Spania", 21_000),
    country("SE", "Sweden", "Sverige", 25_000),
    country("CH", "Switzerland", "Sveits", 8_100),
    country("GB", "United Kingdom", "Storbritannia", 20_000),
    country("US", "United States", "USA", 0),
];

impl Country {
    pub fn find(code: &str) -> Option<&'static Self> {
        COUNTRIES.iter().find(|one| one.code == code)
    }

    /// By its code or by its name, as somebody has typed it.
    pub fn read(text: &str) -> Option<&'static Self> {
        let text = text.trim().to_lowercase();
        COUNTRIES.iter().find(|one| {
            let names = [one.code, one.en, one.nb];
            names.iter().any(|name| name.to_lowercase() == text)
        })
    }

    pub fn name(&self, language: &str) -> &'static str {
        match language.split('-').next() {
            Some("nb" | "nn" | "no") => self.nb,
            _ => self.en,
        }
    }
}

/// What it's called, or the code when the shop doesn't know it.
pub fn name_of(code: &str, language: &str) -> String {
    Country::find(code).map_or_else(|| code.to_owned(), |one| one.name(language).to_owned())
}
