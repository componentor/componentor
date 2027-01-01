//! Money, as a whole number in the smallest unit of its currency. People write and read it with decimals.

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::settings::Settings;

/// No price is higher. All that is added up stays far below what a whole number can hold.
const HIGHEST: i64 = 1_000_000_000_000;

/// A currency, by its code in ISO 4217.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Currency(pub String);

impl Currency {
    /// The one that the shop has chosen.
    pub fn now() -> Result<Self, Error> {
        let settings = Settings::read()?;
        Ok(Self::of(&settings))
    }

    pub fn of(settings: &Settings) -> Self {
        Self(settings.get("currency").unwrap_or("NOK").to_owned())
    }

    /// How many decimals it has.
    pub fn decimals(&self) -> usize {
        match self.0.as_str() {
            "ISK" | "JPY" => 0,
            _ => 2,
        }
    }

    fn one(&self) -> i64 {
        if self.decimals() == 0 { 1 } else { 100 }
    }

    /// Read what somebody has typed, such as `249`, `249,50` or `1 249.50`. `None` when it's no price.
    pub fn read(&self, text: &str) -> Option<i64> {
        let text: String = text.chars().filter(|sign| !sign.is_whitespace()).collect();
        let (whole, part) = text.split_once([',', '.']).unwrap_or((&text, ""));
        let is_number = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
        if whole.is_empty() || !is_number(whole) || !is_number(part) || part.len() > 2 {
            return None;
        }
        let whole: i64 = whole.parse().ok()?;
        let hundredths: i64 = format!("{part:0<2}").parse().ok()?;
        if self.decimals() == 0 && hundredths != 0 {
            return None;
        }
        let amount = whole.checked_mul(self.one())? + if self.decimals() == 0 { 0 } else { hundredths };
        (amount <= HIGHEST).then_some(amount)
    }

    /// As programs read it, such as `249.00`.
    pub fn plain(&self, amount: i64) -> String {
        if self.decimals() == 0 {
            return amount.to_string();
        }
        format!("{}.{:02}", amount / 100, amount % 100)
    }

    /// The same sum, written when the shop had another currency. Nothing is exchanged: 249 stays 249.
    pub fn from(&self, amount: i64, other: &Self) -> i64 {
        match (other.decimals(), self.decimals()) {
            (0, 2) => amount.saturating_mul(100),
            (2, 0) => (amount + 50) / 100,
            _ => amount,
        }
    }

    /// As people read it in this language, such as `1 249,50 kr` or `€1,249.50`.
    pub fn written(&self, amount: i64, language: &str) -> String {
        let is_english = language == "en" || language.starts_with("en-");
        let (between, point) = if is_english { (',', '.') } else { ('\u{a0}', ',') };
        let digits = (amount / self.one()).to_string();
        let mut whole = String::new();
        for (place, digit) in digits.chars().enumerate() {
            if place > 0 && (digits.len() - place).is_multiple_of(3) {
                whole.push(between);
            }
            whole.push(digit);
        }
        if self.decimals() > 0 {
            whole.push(point);
            whole.push_str(&format!("{:02}", amount % 100));
        }
        let sign = match self.0.as_str() {
            "NOK" | "SEK" | "DKK" => "kr",
            "EUR" => "€",
            "USD" => "$",
            "GBP" => "£",
            code => code,
        };
        match (is_english, sign) {
            (true, "€" | "$" | "£") => format!("{sign}{whole}"),
            // More countries than one say `kr`, and only they know which one is meant.
            (true, _) => format!("{}\u{a0}{whole}", self.0),
            (false, _) => format!("{whole}\u{a0}{sign}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_write_prices_in_many_ways() {
        let kroner = Currency("NOK".to_owned());
        for (text, amount) in [
            ("249", 24_900),
            ("249,5", 24_950),
            (" 1 249.50 ", 124_950),
            ("0", 0),
            ("0,05", 5),
        ] {
            assert_eq!(kroner.read(text), Some(amount), "{text}");
        }
        for text in [
            "",
            "-5",
            "abc",
            "1,249",
            "1.249,50",
            "5 kr",
            "99999999999999999999",
            ",5",
        ] {
            assert_eq!(kroner.read(text), None, "{text}");
        }
        let yen = Currency("JPY".to_owned());
        assert_eq!(
            (yen.read("500"), yen.read("500.00"), yen.read("5.5")),
            (Some(500), Some(500), None)
        );
        assert_eq!(yen.plain(500), "500");
        assert_eq!((yen.from(24_950, &kroner), kroner.from(500, &yen)), (250, 50_000));
    }

    #[test]
    fn it_is_written_as_people_read_it() {
        let in_words = |code: &str, amount, language| {
            Currency(code.to_owned())
                .written(amount, language)
                .replace('\u{a0}', " ")
        };
        assert_eq!(in_words("NOK", 124_950, "nb"), "1 249,50 kr");
        assert_eq!(in_words("NOK", 124_950, "en"), "NOK 1,249.50");
        assert_eq!(in_words("EUR", 5, "en"), "€0.05");
        assert_eq!(in_words("EUR", 123_456_789, "de"), "1 234 567,89 €");
        assert_eq!(in_words("JPY", 1_000, "nb"), "1 000 JPY");
        assert_eq!(Currency("NOK".to_owned()).plain(24_905), "249.05");
    }
}
