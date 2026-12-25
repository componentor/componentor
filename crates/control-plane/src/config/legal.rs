use laravel::config::Section;
use laravel::time::civil::Date;

/// The terms and the privacy policy (`src/legal.rs`).
#[derive(Debug, Section)]
pub struct Legal {
    /// The day from which they say how installations of Componentor are counted, such as `2027-01-05`. Without it, the
    /// texts from before that apply, and nobody is counted.
    #[env("COUNTING_WORDS_FROM")]
    pub counting_words_from: Option<Date>,
}
