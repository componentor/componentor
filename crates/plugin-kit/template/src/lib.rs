use componentor_plugin_sdk::elements::Asked;
use componentor_plugin_sdk::{Error, plugin};
use serde_json::{Value, json};

// The names are those in `functions` in plugin.json.
plugin! {
    "hello" => hello,
}

/// What the element in `elements/hello` shows.
fn hello(asked: Asked) -> Result<Value, Error> {
    let name = match asked.text("name") {
        Some(name) if !name.is_empty() => name,
        _ => "world",
    };
    Ok(json!({ "line": format!("Hello, {name}!") }))
}

#[cfg(test)]
mod tests {
    use componentor_plugin_sdk::testing::Site;

    use super::*;

    #[test]
    fn it_says_hello() {
        let site = Site::new(include_str!("../plugin.json"));
        let asked = json!({ "element": { "type": "%slug%/hello", "props": { "name": "Bo" } }, "language": "en" });
        let asked = serde_json::from_value(asked).unwrap();
        let given = site.run(|| hello(asked)).unwrap();
        assert_eq!(given["line"], "Hello, Bo!");
    }
}
