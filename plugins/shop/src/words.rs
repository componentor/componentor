//! What the plugin says itself, in the languages of the site.

/// All of it in one language.
#[derive(Debug)]
pub struct Words {
    // Why a product can’t go live.
    pub sale_not_lower: &'static str,
    pub sale_without_price: &'static str,
    pub sale_ends_first: &'static str,
    pub no_address: &'static str,
    pub nothing_varies: &'static str,
    pub attribute_not_live: &'static str,
    pub attribute_without_name: &'static str,
    // The panel beside a product.
    pub how_many: &'static str,
    pub shared: &'static str,
    pub unnamed: &'static str,
    pub nothing_counted: &'static str,
    pub save_stock: &'static str,
    pub variations: &'static str,
    pub variations_now: &'static str,
    pub make_all: &'static str,
    pub price_all: &'static str,
    pub price_for_all: &'static str,
    pub priced: &'static str,
    pub gone: &'static str,
    pub may_not_count: &'static str,
    pub stock_saved: &'static str,
    pub no_number: &'static str,
    pub too_many: &'static str,
    pub all_there: &'static str,
    // What visitors read.
    pub sold_out: &'static str,
    pub backorder: &'static str,
    pub in_stock: &'static str,
    pub weight: &'static str,
    pub size: &'static str,
    pub sku: &'static str,
    pub buy: &'static str,
    // The page about the shop.
    pub products: &'static str,
    pub few: &'static str,
    pub none_left: &'static str,
    pub look_after: &'static str,
    pub product: &'static str,
    pub left_column: &'static str,
    pub enough: &'static str,
    pub begin: &'static str,
    pub begin_2: &'static str,
    // For programs and AI tools.
    pub no_name: &'static str,
    pub not_an_object: &'static str,
    pub too_much_at_once: &'static str,
    pub no_variation: &'static str,
    /// Decimals have a comma before them.
    pub has_comma: bool,
    no_price: [&'static str; 2],
    no_option: [&'static str; 2],
    no_attribute: [&'static str; 2],
    twice: [&'static str; 2],
    without_options: [&'static str; 2],
    any: [&'static str; 2],
    sku_taken: [&'static str; 2],
    unknown: [&'static str; 2],
    wrong_value: [&'static str; 2],
    left: [&'static str; 2],
    made: [&'static str; 2],
}

static ENGLISH: Words = Words {
    sale_not_lower: "The price on sale must be lower than the price.",
    sale_without_price: "There is a price on sale, but no price.",
    sale_ends_first: "The sale ends before it begins.",
    no_address: "Write where it’s sold: an address that begins with https://",
    nothing_varies: "Add an attribute with “Use it for variations”, such as size, before the variations.",
    attribute_not_live: "One of the attributes isn’t published. Publish it under Attributes first.",
    attribute_without_name: "An attribute needs a name, without a colon in it.",
    how_many: "How many there are",
    shared: "All variations without a number of their own",
    unnamed: "A variation without choices",
    nothing_counted: "Turn on “Count how many there are” under Inventory, and write the number here.",
    save_stock: "Save the number",
    variations: "Variations",
    variations_now: "In the draft",
    make_all: "Make every variation",
    price_all: "Give all of them this price",
    price_for_all: "Price",
    priced: "All variations have the price now, in the draft.",
    gone: "The product isn’t there any more.",
    may_not_count: "Only somebody who may publish this product can change how many there are.",
    stock_saved: "The number is saved, and counts at once.",
    no_number: "Write a whole number.",
    too_many: "That makes more than 100 variations. Use fewer choices.",
    all_there: "Every variation is there already.",
    sold_out: "Sold out",
    backorder: "Can be ordered, and takes longer",
    in_stock: "In stock",
    weight: "Weight",
    size: "Size",
    sku: "SKU",
    buy: "Buy it here",
    products: "Products for sale",
    few: "Few left",
    none_left: "Sold out",
    look_after: "Look after these",
    product: "Product",
    left_column: "Stock",
    enough: "There is enough of everything that is counted.",
    begin: "How to begin",
    begin_2: "To show several on a page, open it in the page builder and add the element Products.",
    no_name: "A product needs a name.",
    not_an_object: "Send an object with what to write.",
    too_much_at_once: "At most 50 at once.",
    no_variation: "The product has no such variation.",
    has_comma: false,
    no_price: ["“", "” isn’t a price. Write it such as 249 or 249.50."],
    no_option: ["“", "” isn’t one of the choices. Write it such as Size: Large."],
    no_attribute: ["“", "” isn’t an attribute that is used for variations."],
    twice: ["“", "” is there twice."],
    without_options: ["“", "” has no choices."],
    any: ["Any ", ""],
    sku_taken: ["Another product has the SKU “", "”."],
    unknown: ["`", "` isn’t something that can be written here."],
    wrong_value: ["`", "` has a value that can’t be used."],
    left: ["Only ", " left"],
    made: ["", " variations are in the draft. Give them prices."],
};

static NORWEGIAN: Words = Words {
    sale_not_lower: "Tilbudsprisen må være lavere enn prisen.",
    sale_without_price: "Det er en tilbudspris, men ingen pris.",
    sale_ends_first: "Tilbudet slutter før det begynner.",
    no_address: "Skriv hvor det selges: en adresse som begynner med https://",
    nothing_varies: "Legg til en egenskap med «Bruk den til varianter», som størrelse, før variantene.",
    attribute_not_live: "En av egenskapene er ikke publisert. Publiser den under Egenskaper først.",
    attribute_without_name: "En egenskap må ha et navn, uten kolon i.",
    how_many: "Hvor mange det er",
    shared: "Alle varianter uten et eget antall",
    unnamed: "En variant uten valg",
    nothing_counted: "Slå på «Tell hvor mange det er» under Beholdning, og skriv antallet her.",
    save_stock: "Lagre antallet",
    variations: "Varianter",
    variations_now: "I utkastet",
    make_all: "Lag alle varianter",
    price_all: "Gi alle denne prisen",
    price_for_all: "Pris",
    priced: "Alle variantene har prisen nå, i utkastet.",
    gone: "Produktet finnes ikke lenger.",
    may_not_count: "Bare den som kan publisere dette produktet, kan endre hvor mange det er.",
    stock_saved: "Antallet er lagret, og gjelder med en gang.",
    no_number: "Skriv et helt tall.",
    too_many: "Det blir mer enn 100 varianter. Bruk færre valg.",
    all_there: "Alle variantene er der allerede.",
    sold_out: "Utsolgt",
    backorder: "Kan bestilles, og tar lengre tid",
    in_stock: "På lager",
    weight: "Vekt",
    size: "Mål",
    sku: "Varenummer",
    buy: "Kjøp det her",
    products: "Produkter til salgs",
    few: "Få igjen",
    none_left: "Utsolgt",
    look_after: "Se etter disse",
    product: "Produkt",
    left_column: "Lager",
    enough: "Det er nok av alt som telles.",
    begin: "Slik begynner du",
    begin_2: "For å vise flere på en side åpner du den i sidebyggeren og legger til elementet Produkter.",
    no_name: "Et produkt må ha et navn.",
    not_an_object: "Send et objekt med det som skal skrives.",
    too_much_at_once: "Høyst 50 om gangen.",
    no_variation: "Produktet har ingen slik variant.",
    has_comma: true,
    no_price: ["«", "» er ikke en pris. Skriv den som 249 eller 249,50."],
    no_option: ["«", "» er ikke et av valgene. Skriv det som Størrelse: Stor."],
    no_attribute: ["«", "» er ikke en egenskap som brukes til varianter."],
    twice: ["«", "» er der to ganger."],
    without_options: ["«", "» har ingen valg."],
    any: ["Valgfri ", ""],
    sku_taken: ["Et annet produkt har varenummeret «", "»."],
    unknown: ["`", "` kan ikke skrives her."],
    wrong_value: ["`", "` har en verdi som ikke kan brukes."],
    left: ["Bare ", " igjen"],
    made: ["", " varianter er i utkastet. Gi dem priser."],
};

impl Words {
    pub fn of(language: &str) -> &'static Self {
        match language.split('-').next() {
            Some("nb" | "nn" | "no") => &NORWEGIAN,
            _ => &ENGLISH,
        }
    }

    /// This in the language of the words.
    pub const fn pick(&self, english: &'static str, norwegian: &'static str) -> &'static str {
        if self.has_comma { norwegian } else { english }
    }

    /// A number in a field, as people here write it, such as `249,50`.
    pub fn typed(&self, number: &str) -> String {
        if self.has_comma {
            number.replace('.', ",")
        } else {
            number.to_owned()
        }
    }

    pub fn no_price(&self, what: &str) -> String {
        around(self.no_price, what)
    }

    pub fn no_option(&self, what: &str) -> String {
        around(self.no_option, what)
    }

    pub fn no_attribute(&self, what: &str) -> String {
        around(self.no_attribute, what)
    }

    pub fn twice(&self, what: &str) -> String {
        around(self.twice, what)
    }

    pub fn without_options(&self, what: &str) -> String {
        around(self.without_options, what)
    }

    pub fn any(&self, what: &str) -> String {
        around(self.any, what)
    }

    pub fn sku_taken(&self, what: &str) -> String {
        around(self.sku_taken, what)
    }

    pub fn unknown(&self, what: &str) -> String {
        around(self.unknown, what)
    }

    pub fn wrong_value(&self, what: &str) -> String {
        around(self.wrong_value, what)
    }

    pub fn left(&self, number: i64) -> String {
        around(self.left, &number.to_string())
    }

    pub fn made(&self, number: usize) -> String {
        around(self.made, &number.to_string())
    }
}

fn around([before, after]: [&str; 2], what: &str) -> String {
    let what: String = what.chars().take(100).collect();
    format!("{before}{what}{after}")
}

#[cfg(test)]
mod tests {
    use super::Words;

    #[test]
    fn a_number_in_a_field_is_written_as_people_write_it() {
        assert_eq!(Words::of("nb").typed("348.50"), "348,50");
        assert_eq!(Words::of("en").typed("348.50"), "348.50");
    }
}
