//! Counts how many real drawings stay drawings, and says what the largest of them take:
//!
//! ```sh
//! cargo run --release -p componentor-pictures --example stay_drawings -- <file with one path per line>
//! ```

use componentor_pictures::{Limits, make, svg};

fn main() {
    let list = std::env::args().nth(1).expect("Give a file with one path per line.");
    let list = std::fs::read_to_string(list).unwrap();
    let mut stay = Vec::new();
    let mut others = std::collections::BTreeMap::<String, u32>::new();
    for path in list.lines() {
        let file = std::fs::read(path).unwrap_or_default();
        match make(&file, &Limits::default()) {
            Ok(made) => {
                let copy = std::str::from_utf8(&made.copies[0].bytes).unwrap();
                stay.push((svg::cost(copy).unwrap(), path));
            }
            Err(refused) => *others.entry(format!("{refused:?}")).or_default() += 1,
        }
    }
    let all = list.lines().count();
    #[allow(clippy::cast_precision_loss)] // There are never so many.
    let part = 100.0 * stay.len() as f64 / all as f64;
    println!("{} of {all} stay drawings ({part:.2} %)", stay.len());
    for (why, count) in others {
        println!("{count}: {why}");
    }
    stay.sort_by(|(one, _), (other, _)| other.share().total_cmp(&one.share()));
    for (cost, path) in stay.iter().take(5) {
        println!("{:.2} of what one may be: {cost:?} {path}", cost.share());
    }
}
