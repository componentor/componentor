//! Links to what has another address now (record 0017). A link on a page is an address, so it stays as somebody wrote it, and
//! visitors get where it leads.

use serde_json::Value as Json;

use super::element::Kind;
use super::{Element, Page};

impl Element {
    fn send_links_on(&mut self, to: &dyn Fn(&str) -> Option<String>) {
        let send = |link: &mut Json| {
            if let Some(address) = link.as_str().and_then(to) {
                *link = address.into();
            }
        };
        let known = self.known.clone();
        for setting in known.0.iter().flat_map(|known| &known.settings) {
            match setting.kind {
                Kind::Link => {
                    if let Some(link) = self.props.get_mut(&setting.name) {
                        send(link);
                    }
                }
                Kind::RichText => {
                    let marks = self.props.get_mut("marks").and_then(Json::as_array_mut);
                    for link in marks.into_iter().flatten().filter_map(|mark| mark.get_mut("href")) {
                        send(link);
                    }
                }
                _ => {}
            }
        }
        for element in self.slots.values_mut().flatten() {
            element.send_links_on(to);
        }
    }
}

impl Page {
    /// Every link on it leads where `to` says, or where it did when that is `None`.
    pub(crate) fn send_links_on(&mut self, to: &dyn Fn(&str) -> Option<String>) {
        for element in &mut self.root {
            element.send_links_on(to);
        }
    }
}
