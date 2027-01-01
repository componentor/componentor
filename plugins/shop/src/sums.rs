//! What a cart comes to: the lines, the discounts, the shipping and the taxes. It's only whole numbers in the smallest unit of the
//! currency, and every number is rounded once, so the parts always add up to the whole.
//!
//! Prices are with or without tax, as the shop has chosen. The tax of a line is made from what the line costs after its discounts.
//! What a discount takes from the tax is the difference between before and after it, and so it adds up too.

/// 100%, in thousandths of a percent.
const WHOLE: i128 = 100_000;

/// Something in a cart.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Thing {
    /// What one of it costs, as the shop writes its prices.
    pub price: i64,
    pub quantity: i64,
    /// The rate of its tax, in thousandths of a percent.
    pub rate: i64,
    pub is_on_sale: bool,
}

/// What a coupon takes off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Off {
    /// In thousandths of a percent.
    Percent(i64),
    /// From the whole cart.
    Cart(i64),
    /// From each thing.
    Each(i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cut {
    pub off: Off,
    /// Nothing is taken off what is on sale already.
    pub not_on_sale: bool,
}

/// An amount without tax, and its tax.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Amount {
    pub net: i64,
    pub tax: i64,
}

impl Amount {
    /// What somebody pays.
    pub const fn gross(self) -> i64 {
        self.net + self.tax
    }

    /// As the shop writes its prices.
    pub const fn written(self, includes_tax: bool) -> i64 {
        if includes_tax { self.gross() } else { self.net }
    }

    const fn plus(self, other: Self) -> Self {
        Self {
            net: self.net + other.net,
            tax: self.tax + other.tax,
        }
    }

    const fn minus(self, other: Self) -> Self {
        Self {
            net: self.net - other.net,
            tax: self.tax - other.tax,
        }
    }

    /// Of something that costs this much, as the shop writes its prices.
    pub fn of(price: i64, rate: i64, includes_tax: bool) -> Self {
        let rate = rate.max(0);
        if includes_tax {
            let tax = share(price, rate, i64::try_from(WHOLE).unwrap_or(i64::MAX) + rate);
            Self { net: price - tax, tax }
        } else {
            Self {
                net: price,
                tax: share(price, rate, i64::try_from(WHOLE).unwrap_or(i64::MAX)),
            }
        }
    }
}

/// One line, before and after the discounts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Line {
    pub before: Amount,
    pub after: Amount,
}

/// The tax of one rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tax {
    pub rate: i64,
    pub tax: i64,
}

/// All of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sums {
    pub includes_tax: bool,
    /// In the order of the things.
    pub lines: Vec<Line>,
    /// What each coupon takes off, in their order.
    pub cuts: Vec<Amount>,
    pub shipping: Amount,
    /// The lines before the discounts.
    pub subtotal: Amount,
    pub discount: Amount,
    /// What somebody pays.
    pub total: i64,
    pub total_tax: i64,
    /// The highest rate first, and only those with something in them.
    pub taxes: Vec<Tax>,
}

/// `amount * part / whole`, to the nearest one. Half goes up.
pub fn share(amount: i64, part: i64, whole: i64) -> i64 {
    if whole <= 0 {
        return 0;
    }
    let (amount, part, whole) = (i128::from(amount), i128::from(part), i128::from(whole));
    let rounded = (2 * amount * part + whole).div_euclid(2 * whole);
    i64::try_from(rounded).unwrap_or(if rounded < 0 { i64::MIN } else { i64::MAX })
}

/// Take this off, shared over the lines by what is left of each. Each gets the whole part of its share, and what is over then goes to
/// those that lost the most by that.
fn shared(off: i64, left: &[i64]) -> Vec<i64> {
    let all: i64 = left.iter().sum();
    let off = off.clamp(0, all);
    if all == 0 {
        return vec![0; left.len()];
    }
    let part = |one: i64| i128::from(off) * i128::from(one);
    let mut shares: Vec<i64> = left
        .iter()
        .map(|one| i64::try_from(part(*one) / i128::from(all)).unwrap_or(0))
        .collect();
    let mut over = off - shares.iter().sum::<i64>();
    let mut order: Vec<usize> = (0..left.len()).collect();
    order.sort_by_key(|place| std::cmp::Reverse(part(left[*place]) % i128::from(all)));
    for place in order {
        if over == 0 {
            break;
        }
        if shares[place] < left[place] {
            shares[place] += 1;
            over -= 1;
        }
    }
    shares
}

/// Add everything up. `shipping` is what it costs, and the rate of its tax.
pub fn sums(things: &[Thing], cuts: &[Cut], shipping: Option<(i64, i64)>, includes_tax: bool) -> Sums {
    let whole = |thing: &Thing| thing.price * thing.quantity;
    let amount = |thing: &Thing, price: i64| Amount::of(price, thing.rate, includes_tax);
    let mut left: Vec<i64> = things.iter().map(whole).collect();
    let mut taken = Vec::new();
    for cut in cuts {
        let of: Vec<i64> = things
            .iter()
            .zip(&left)
            .map(|(thing, left)| if cut.not_on_sale && thing.is_on_sale { 0 } else { *left })
            .collect();
        let off: Vec<i64> = match cut.off {
            Off::Percent(percent) => of
                .iter()
                .map(|one| share(*one, percent.clamp(0, 100_000), 100_000))
                .collect(),
            Off::Cart(off) => shared(off, &of),
            Off::Each(off) => things
                .iter()
                .zip(&of)
                .map(|(thing, one)| off.max(0).saturating_mul(thing.quantity).min(*one))
                .collect(),
        };
        let mut together = Amount::default();
        for ((thing, left), off) in things.iter().zip(&mut left).zip(off) {
            let before = amount(thing, *left);
            *left -= off;
            together = together.plus(before.minus(amount(thing, *left)));
        }
        taken.push(together);
    }
    let lines: Vec<Line> = things
        .iter()
        .zip(&left)
        .map(|(thing, left)| Line {
            before: amount(thing, whole(thing)),
            after: amount(thing, *left),
        })
        .collect();
    let (sent, sent_rate) = shipping.unwrap_or_default();
    let sent = Amount::of(sent, sent_rate, includes_tax);
    let add = |all: Amount, one: Amount| all.plus(one);
    let after = lines
        .iter()
        .map(|line| line.after)
        .fold(Amount::default(), add)
        .plus(sent);
    let mut taxes: Vec<Tax> = Vec::new();
    let each = things
        .iter()
        .zip(&lines)
        .map(|(thing, line)| (thing.rate, line.after.tax));
    for (rate, tax) in each.chain([(sent_rate, sent.tax)]).filter(|(_, tax)| *tax != 0) {
        match taxes.iter_mut().find(|one| one.rate == rate) {
            Some(one) => one.tax += tax,
            None => taxes.push(Tax { rate, tax }),
        }
    }
    taxes.sort_by_key(|one| std::cmp::Reverse(one.rate));
    Sums {
        includes_tax,
        subtotal: lines.iter().map(|line| line.before).fold(Amount::default(), add),
        discount: taken.iter().copied().fold(Amount::default(), add),
        lines,
        cuts: taken,
        shipping: sent,
        total: after.gross(),
        total_tax: after.tax,
        taxes,
    }
}

/// The tax in one of several refunds of an order: what all of them have together now, without what those before had. So when everything
/// is paid back, it's exactly the tax of the order.
pub fn tax_of_refund(total: i64, tax: i64, before: i64, amount: i64) -> i64 {
    share(tax, before + amount, total) - share(tax, before, total)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers that look as if they came by chance, and are the same each time.
    struct Dice(u64);

    impl Dice {
        fn up_to(&mut self, most: i64) -> i64 {
            // SplitMix64.
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut one = self.0;
            one = (one ^ (one >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            one = (one ^ (one >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            one ^= one >> 31;
            i64::try_from(one % u64::try_from(most + 1).unwrap()).unwrap()
        }

        fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
            all[usize::try_from(self.up_to(i64::try_from(all.len()).unwrap() - 1)).unwrap()]
        }
    }

    #[test]
    fn the_parts_always_add_up() {
        let mut dice = Dice(19);
        for number in 0..20_000 {
            let most = dice.one_of(&[9, 999, 99_999, 1_000_000_000_000]);
            let things: Vec<Thing> = (0..=dice.up_to(7))
                .map(|_| Thing {
                    price: dice.up_to(most),
                    quantity: 1 + dice.up_to(12),
                    rate: dice.one_of(&[0, 8_100, 12_000, 15_000, 25_000, 25_500]),
                    is_on_sale: dice.up_to(3) == 0,
                })
                .collect();
            let cuts: Vec<Cut> = (0..dice.up_to(3))
                .map(|_| Cut {
                    off: match dice.up_to(2) {
                        0 => Off::Percent(dice.up_to(100_000)),
                        1 => Off::Cart(dice.up_to(most * 3)),
                        _ => Off::Each(dice.up_to(most)),
                    },
                    not_on_sale: dice.up_to(2) == 0,
                })
                .collect();
            let shipping = (dice.up_to(2) > 0).then(|| (dice.up_to(20_000), dice.one_of(&[0, 25_000])));
            let includes = dice.up_to(1) == 0;
            let sums = sums(&things, &cuts, shipping, includes);
            let about = format!("{number}: {things:?} {cuts:?} {shipping:?} {includes} gives {sums:?}");

            let net: i64 = sums.lines.iter().map(|line| line.after.net).sum::<i64>() + sums.shipping.net;
            assert_eq!(net + sums.total_tax, sums.total, "{about}");
            assert_eq!(
                sums.taxes.iter().map(|one| one.tax).sum::<i64>(),
                sums.total_tax,
                "{about}"
            );
            assert_eq!(
                sums.subtotal.gross() - sums.discount.gross() + sums.shipping.gross(),
                sums.total,
                "{about}"
            );
            assert_eq!(
                sums.subtotal.net - sums.discount.net + sums.shipping.net,
                net,
                "{about}"
            );
            for (thing, line) in things.iter().zip(&sums.lines) {
                assert_eq!(line.before.written(includes), thing.price * thing.quantity, "{about}");
                assert!(line.after.net >= 0 && line.after.tax >= 0, "{about}");
                assert!(line.after.written(includes) <= line.before.written(includes), "{about}");
            }
            // A coupon for the cart takes off exactly what it says, as long as there is so much.
            if let ([cut], true) = (cuts.as_slice(), includes)
                && let (Off::Cart(off), false) = (cut.off, cut.not_on_sale)
            {
                assert_eq!(sums.discount.gross(), off.min(sums.subtotal.gross()), "{about}");
            }

            // Paid back in parts, with the same tax in all as was paid.
            let (mut back, mut tax_back) = (0, 0);
            while back < sums.total {
                let some = (1 + dice.up_to(sums.total)).min(sums.total - back);
                let tax = tax_of_refund(sums.total, sums.total_tax, back, some);
                assert!((0..=some).contains(&tax), "{about}");
                (back, tax_back) = (back + some, tax_back + tax);
            }
            assert_eq!(tax_back, sums.total_tax, "{about}");
        }
    }

    #[test]
    fn tax_is_in_the_price_or_on_top_of_it() {
        let bread = Thing {
            price: 24_900,
            quantity: 2,
            rate: 25_000,
            is_on_sale: false,
        };
        let within = sums(&[bread], &[], Some((9_900, 25_000)), true);
        assert_eq!((within.total, within.total_tax), (59_700, 11_940));
        let on_top = sums(&[bread], &[], Some((9_900, 25_000)), false);
        assert_eq!((on_top.total, on_top.total_tax), (74_625, 14_925));
        // 1 øre of three things goes to somebody.
        let penny = Thing {
            price: 1,
            quantity: 1,
            rate: 0,
            is_on_sale: false,
        };
        let cut = |off| Cut {
            off,
            not_on_sale: false,
        };
        let one = sums(&[penny; 3], &[cut(Off::Cart(1))], None, true);
        assert_eq!((one.total, one.discount.gross()), (2, 1));
        let half = sums(&[bread], &[cut(Off::Percent(50_000)), cut(Off::Each(100))], None, true);
        assert_eq!(
            (half.total, half.cuts[0].gross(), half.cuts[1].gross()),
            (24_700, 24_900, 200)
        );
        let sale = Thing {
            is_on_sale: true,
            ..bread
        };
        let not = Cut {
            off: Off::Percent(50_000),
            not_on_sale: true,
        };
        assert_eq!(sums(&[bread, sale], &[not], None, true).total, 74_700);
    }
}
