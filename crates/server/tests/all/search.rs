//! What a site says to search engines, to those who share its links and to AI tools (record 0016).

use componentor_core::content::language::{self, Language};
use componentor_storage_conformance::{World, apply};
use componentor_store_laravel::LaravelStore;
use laravel::db::{self, values};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value as Json, json};

use crate::media::keep_files_apart;
use crate::photos::photo;
use crate::support::*;

const SETTINGS: &str = "/dashboard/settings/search";
const SITE: &str = "http://localhost";

/// The structured data of a page. It has at most one block of it, and no other script.
pub fn data_of(page: &TestResponse) -> Option<Json> {
    let html = page.text();
    let mut scripts = html.split("<script").skip(1);
    let data = scripts.next().map(|script| {
        let json = script.strip_prefix(" type=\"application/ld+json\">").expect(script);
        serde_json::from_str(json.split("</script>").next().unwrap()).unwrap()
    });
    assert_eq!(scripts.next(), None);
    data
}

/// How the settings say that the front page looks to search engines: its title and its description.
fn looks(page: &TestResponse) -> (String, String) {
    let html = page.text();
    let said = |name: &str| {
        let (_, rest) = html.split_once(&format!("{name}>")).expect(name);
        rest.split_once("</").unwrap().0.to_owned()
    };
    (said("data-found-title"), said("data-found-text"))
}

/// The same as visitors get it.
fn told(page: &TestResponse) -> (String, String) {
    let html = page.text();
    let title = html.split_once("<title>").unwrap().1.split_once("</title>").unwrap().0;
    let said = head(page);
    let description = said.iter().find_map(|one| one.strip_prefix("description="));
    (
        title.to_owned(),
        description.unwrap_or("No description yet.").to_owned(),
    )
}

/// Every `<meta>` and `<link>` that says something to others, as `name=value`.
fn head(page: &TestResponse) -> Vec<String> {
    let html = page.text().replace("&#x2f;", "/");
    let mut found = Vec::new();
    for tag in html
        .split('<')
        .filter(|tag| tag.starts_with("meta ") || tag.starts_with("link "))
    {
        let value = |name: &str| {
            tag.split(&format!(" {name}=\""))
                .nth(1)
                .and_then(|rest| rest.split('"').next())
        };
        let name = value("property")
            .or_else(|| value("name"))
            .or_else(|| value("hreflang"))
            .or_else(|| value("rel"));
        let content = value("content").or_else(|| value("href"));
        found.push(format!("{}={}", name.unwrap_or_default(), content.unwrap_or_default()));
    }
    found
}

fn says(page: &TestResponse, all: &[&str]) {
    let head = head(page);
    for one in all {
        assert!(head.iter().any(|said| said == one), "{one}: {head:#?}");
    }
}

/// Every address in a sitemap.
fn locations(xml: &str) -> Vec<&str> {
    xml.split("<loc>")
        .skip(1)
        .map(|rest| rest.split("</loc>").next().unwrap())
        .collect()
}

async fn edit(ann: &mut Browser<'_>, entry: &Json, edits: Json) -> Json {
    let now = ann
        .get(&format!("/api/v1/entries/{}", entry["id"].as_str().unwrap()))
        .await
        .json();
    let path = format!("/entries/{}/edits", entry["id"].as_str().unwrap());
    let edited = ann
        .api(&path, json!({ "version": now["version"], "edits": edits }))
        .await;
    ann.act(&edited["entry"], "publish").await
}

fn set(field: &str, value: impl Into<Json>) -> Json {
    json!({ "do": "set_field", "field": field, "value": value.into() })
}

/// A site in two languages, from the first page to the day when somebody takes it out of search engines.
#[laravel::test]
async fn a_site_is_easy_to_find(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let storage = LaravelStore::new();
    let world = World::default();
    let mut nb = Language::new(world.id(), "nb".parse().unwrap(), "Norsk");
    nb.visible = true;
    let mut builder = world.builder();
    language::add(&storage, &mut builder, &nb).await.unwrap();
    apply(&storage, &builder.build()).await;
    // A site with nothing on it says so, and nothing breaks.
    let robots = app.get("/robots.txt").await;
    robots
        .assert_ok()
        .assert_header("content-type", "text/plain; charset=utf-8");
    assert!(
        robots.text().ends_with(&format!("\nSitemap: {SITE}/sitemap.xml\n")),
        "{}",
        robots.text()
    );
    let empty = app.get("/sitemap.xml").await;
    empty
        .assert_ok()
        .assert_header("content-type", "application/xml; charset=utf-8");
    assert_eq!(locations(&empty.text()), Vec::<&str>::new());

    let loaf = ann.upload("loaf.png", photo(900, 600, 1)).await;
    let title = "Rye </script><script>alert(1)</script>";
    let main = json!({ "picture": loaf["id"], "description": "A loaf" });
    let content = json!({ "root": [{ "type": "core/paragraph", "props": { "text": "Dark & good." } }] });
    let post = json!({ "title": title, "slug": "rye", "content": content, "fields": { "main_picture": main } });
    let rye = ann.api("/content/post", post).await;
    let rye = ann.act(&rye, "publish").await;
    let new = json!({ "title": "Rugbrød", "language": "nb", "translation_of": rye["id"] });
    let brod = ann.api("/content/post", new).await;
    let brod = ann.act(&brod, "publish").await;
    let about = ann.write("page", "About", "Us").await;
    let about = ann.act(&about, "publish").await;
    let team = ann
        .api("/content/page", json!({ "title": "Team", "parent": about["id"] }))
        .await;
    let team = ann.act(&team, "publish").await;
    ann.write("post", "Nobody knows yet", "Text").await;

    // A post: what it's called, where it is in each language, and how it looks where it's shared.
    let shown = app.get("/post/rye").await;
    says(
        &shown,
        &[
            "og:type=article",
            "og:site_name=The Shop",
            "og:url=http://localhost/post/rye",
            "description=Dark &amp; good.",
            "og:description=Dark &amp; good.",
            "og:image:alt=A loaf",
            "twitter:card=summary_large_image",
            "en=http://localhost/post/rye",
            "nb=http://localhost/nb/post/rugbr%C3%B8d",
            "x-default=http://localhost/post/rye",
        ],
    );
    let data = data_of(&shown).unwrap();
    assert_eq!(data["@context"], "https://schema.org");
    let article = &data["@graph"][0];
    assert_eq!(
        (&article["@type"], &article["headline"]),
        (&json!("Article"), &json!(title))
    );
    assert_eq!(
        (&article["description"], &article["inLanguage"]),
        (&json!("Dark & good."), &json!("en"))
    );
    assert!(
        article["image"]["url"]
            .as_str()
            .unwrap()
            .starts_with("http://localhost/media/")
    );
    assert!(article["datePublished"].is_string() && article["dateModified"].is_string());
    assert_eq!(
        (&article["author"], &data["@graph"][1]),
        (&Json::Null, &Json::Null),
        "nothing is made up"
    );
    says(
        &app.get("/nb/post/rugbr%C3%B8d").await,
        &["x-default=http://localhost/post/rye"],
    );
    // A page under another says so. Alone in its language, it names no others.
    let shown = app.get("/about/team").await;
    assert!(!head(&shown).iter().any(|said| said.starts_with("x-default")));
    let data = data_of(&shown).unwrap();
    assert_eq!(data["@graph"][0]["@type"], "WebPage");
    let steps = data["@graph"][1]["itemListElement"].as_array().unwrap();
    let steps: Vec<_> = steps
        .iter()
        .map(|step| (step["name"].as_str().unwrap(), step["item"].as_str().unwrap()))
        .collect();
    let expected = [
        ("The Shop", "http://localhost/"),
        ("About", "http://localhost/about"),
        ("Team", "http://localhost/about/team"),
    ];
    assert_eq!(steps, expected);

    // The lists have what is published, and nothing else. They are kept until something changes.
    let sitemap = app.get("/sitemap.xml").await;
    let tag = sitemap.header("etag").unwrap().to_owned();
    let xml = sitemap.text();
    let mut all = locations(&xml);
    all.sort_unstable();
    let expected = [
        "/",
        "/about",
        "/about/team",
        "/nb",
        "/nb/post/rugbr%C3%B8d",
        "/post/rye",
    ];
    assert_eq!(all, expected.map(|path| format!("{SITE}{path}")));
    assert_eq!(xml.matches("<lastmod>").count(), 4);
    assert_eq!(xml.matches("hreflang=\"x-default\"").count(), 4, "{xml}");
    let again = app.get("/sitemap.xml").header("if-none-match", &tag).await;
    assert_eq!(again.status().as_u16(), 304);
    let for_ai = app.get("/llms.txt").await.text();
    assert!(for_ai.starts_with("# The Shop\n"), "{for_ai}");
    assert!(for_ai.contains("- [About](http://localhost/about)\n"), "{for_ai}");
    assert!(
        for_ai.contains("- [Rye \\</script\\>\\<script\\>alert(1)\\</script\\>](http://localhost/post/rye)\n"),
        "{for_ai}"
    );
    assert!(!for_ai.contains("Nobody") && !xml.contains("nobody"));

    // A new address: the old one leads to it, in one step, and to nothing when it's taken off the site.
    for slug in ["rye-bread", "bread"] {
        edit(&mut ann, &rye, json!([{ "do": "set_slug", "slug": slug }])).await;
    }
    for old in ["/post/rye", "/post/rye-bread", "/post/rye/"] {
        let moved = app.get(old).await;
        assert_eq!(moved.status().as_u16(), 301, "{old}");
        moved
            .assert_header("location", "/post/bread")
            .assert_header("cache-control", "no-cache")
            .assert_header_missing("set-cookie");
    }
    edit(&mut ann, &about, json!([{ "do": "set_slug", "slug": "us" }])).await;
    app.get("/about/team")
        .await
        .assert_status(301)
        .assert_header("location", "/us/team");
    let changed = app.get("/sitemap.xml").header("if-none-match", &tag).await;
    changed
        .assert_ok()
        .assert_see("/post/bread<")
        .assert_dont_see("/post/rye");

    // Somebody's own words for it.
    let own = [
        set("search_title", "Rye bread in Bergen"),
        set("search_description", "Baked <every> day."),
        set(
            "search_picture",
            json!({ "picture": loaf["id"], "description": "The shop" }),
        ),
    ];
    edit(&mut ann, &rye, json!(own)).await;
    let shown = app.get("/post/bread").await;
    shown.assert_see("<title>Rye bread in Bergen</title>");
    says(
        &shown,
        &[
            "og:title=Rye bread in Bergen",
            "og:description=Baked &lt;every&gt; day.",
            "og:image:alt=The shop",
        ],
    );
    assert_eq!(data_of(&shown).unwrap()["@graph"][0]["headline"], "Rye bread in Bergen");

    // The front page.
    let form = [
        ("version", "0"),
        ("description:en", "Bread & cakes."),
        ("description:nb", "Brød."),
    ];
    ann.post(SETTINGS, &form).await.assert_redirect_to(SETTINGS);
    let front = app.get("/").await;
    says(
        &front,
        &[
            "og:type=website",
            "og:title=The Shop",
            "og:description=Bread &amp; cakes.",
            "og:image:alt=The shop",
            "nb=http://localhost/nb",
            "x-default=http://localhost/",
        ],
    );
    let data = data_of(&front).unwrap();
    assert_eq!(
        (&data["@type"], &data["description"]),
        (&json!("WebSite"), &json!("Bread & cakes."))
    );
    says(&app.get("/nb").await, &["description=Brød."]);
    let for_ai = app.get("/llms.txt").await.text();
    assert!(
        for_ai.contains("\n> Bread & cakes.\n") && for_ai.contains("Brød."),
        "{for_ai}"
    );

    // Somebody wants two of them left out, and then the whole site.
    edit(&mut ann, &brod, json!([set("search_hidden", true)])).await;
    edit(&mut ann, &team, json!([set("search_hidden", true)])).await;
    let hidden = app.get("/us/team").await;
    hidden
        .assert_ok()
        .assert_header("x-robots-tag", "noindex")
        .assert_see("content=\"noindex\"");
    assert_eq!(data_of(&hidden), None);
    let shown = app.get("/post/bread").await;
    assert!(
        !head(&shown).iter().any(|said| said.starts_with("nb=")),
        "{:?}",
        head(&shown)
    );
    let sitemap = app.get("/sitemap.xml").await.text();
    let for_ai = app.get("/llms.txt").await.text();
    for text in [&sitemap, &for_ai] {
        assert!(
            text.contains("/post/bread") && !text.contains("/us/team") && !text.contains("rugbr"),
            "{text}"
        );
    }
    let version = ann.get("/api/v1/search-engines").await.json()["version"].to_string();
    let form = [
        ("version", version.as_str()),
        ("description:en", "Bread"),
        ("hidden", "on"),
    ];
    ann.post(SETTINGS, &form).await.assert_redirect_to(SETTINGS);
    for path in ["/", "/nb", "/post/bread"] {
        let page = app.get(path).await;
        page.assert_ok()
            .assert_header("x-robots-tag", "noindex")
            .assert_see("content=\"noindex\"");
        assert_eq!(data_of(&page), None);
    }
    for path in ["/sitemap.xml", "/sitemap-1.xml", "/llms.txt"] {
        app.get(path).await.assert_status(404);
    }
    let robots = app.get("/robots.txt").await.text();
    assert!(
        !robots.contains("Sitemap") && !robots.contains("Disallow: /\n"),
        "{robots}"
    );

    // What is taken off the site gives nothing away, at its address or at an old one.
    ann.act(&rye, "unpublish").await;
    let never = app.get("/post/there-never-was-one").await.text();
    for path in ["/post/bread", "/post/rye"] {
        let gone = app.get(path).await;
        assert_eq!((gone.status().as_u16(), gone.text()), (404, never.clone()), "{path}");
    }
}

#[laravel::test]
async fn a_long_list_of_addresses_is_in_parts(app: Application) {
    let mut ann = ann(&app).await;
    let first = ann.write("page", "First", "Text").await;
    ann.act(&first, "publish").await;
    let at = componentor_accounts::session::now();
    let rows: Vec<_> = (0..500)
        .map(|number| {
            values! {
                id: laravel::str::uuid7(), version: 1, clocks: "{}", type: "post", status: "publish", title: "Bread",
                slug: format!("bread-{number}"), menu_order: 0, published_at: at, fields: "{}", created_at: at,
                updated_at: at, language: "en", translation_group: laravel::str::uuid7(),
            }
        })
        .collect();
    for rows in rows.chunks(100) {
        db::table("posts").insert(rows.to_vec()).await.unwrap();
    }
    let index = app.get("/sitemap.xml").await.text();
    let parts = locations(&index);
    assert_eq!(
        parts,
        ["http://localhost/sitemap-1.xml", "http://localhost/sitemap-2.xml"]
    );
    let mut all = Vec::new();
    for part in parts {
        let xml = app.get(part.strip_prefix(SITE).unwrap()).await.assert_ok().text();
        all.extend(locations(&xml).into_iter().map(ToOwned::to_owned));
    }
    let count = all.len();
    all.sort_unstable();
    all.dedup();
    // The front page, the first page and the posts, each once.
    assert_eq!((count, all.len()), (502, 502));
    for never in ["/sitemap-3.xml", "/sitemap-0.xml", "/sitemap-01.xml"] {
        app.get(never).await.assert_status(404);
    }
    // The other list is short, and says where the rest is.
    let for_ai = app.get("/llms.txt").await.text();
    assert_eq!(for_ai.matches("- [Bread]").count(), 100);
    assert!(for_ai.ends_with("- [sitemap.xml](http://localhost/sitemap.xml)\n"));
}

/// Who may do what on the page of settings, and what is kept of what somebody typed.
#[laravel::test]
async fn only_those_who_run_the_site_change_what_it_says(app: Application) {
    let mut ann = ann(&app).await;
    let page = ann.get(SETTINGS).await;
    page.assert_ok()
        .assert_see("What the site is about")
        .assert_see("href=\"/llms.txt\"");
    ann.post(SETTINGS, &[("version", "0"), ("description:en", "Bread")])
        .await
        .assert_redirect_to(SETTINGS);
    ann.get(SETTINGS).await.assert_see(">Bread</textarea>");
    // Somebody else was first. What was typed is still there, and nothing was saved.
    let late = [("version", "0"), ("description:en", "Cakes <b>"), ("hidden", "on")];
    ann.post(SETTINGS, &late)
        .await
        .assert_ok()
        .assert_see("role=\"alert\"")
        .assert_see(">Cakes &lt;b&gt;</textarea>")
        .assert_see("value=\"1\"");
    assert_eq!(
        ann.get("/api/v1/search-engines").await.json()["descriptions"],
        json!({ "en": "Bread" })
    );
    let long = "x".repeat(501);
    ann.post(SETTINGS, &[("version", "1"), ("description:en", &long)])
        .await
        .assert_ok()
        .assert_see("role=\"alert\"");
    ann.get("/dashboard/log")
        .await
        .assert_see("Changed what search engines are told");

    let mut bo = invited(&mut ann, ("Bo", "bo@example.com"), "editor").await;
    bo.get(SETTINGS).await.assert_status(403);
    bo.post(SETTINGS, &[("version", "1"), ("hidden", "on")])
        .await
        .assert_status(403);
    let (status, _) = bo
        .try_api("/search-engines", json!({ "version": 1, "hidden": true }))
        .await;
    assert_eq!(status, 403);
    // Those who write see whether anybody can find it.
    assert_eq!(bo.get("/api/v1/search-engines").await.json()["hidden"], false);
    let first = format!("/dashboard/sign-in?next={SETTINGS}");
    app.get(SETTINGS).await.assert_redirect_to(&first);
}

/// What is around a page changes nothing in what search engines are told about it, and neither is a template told to them.
#[laravel::test]
async fn templates_take_nothing_from_what_others_are_told(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let loaf = ann.upload("loaf.png", photo(900, 600, 1)).await;
    let main = json!({ "picture": loaf["id"], "description": "A loaf" });
    let content = json!({ "root": [{ "type": "core/paragraph", "props": { "text": "Dark and good." } }] });
    let post = json!({ "title": "Rye", "content": content, "fields": { "main_picture": main } });
    let rye = ann.api("/content/post", post).await;
    ann.act(&rye, "publish").await;
    let about = ann.write("page", "About", "Us").await;
    ann.act(&about, "publish").await;
    ann.post(SETTINGS, &[("version", "0"), ("description:en", "Bread and cakes.")])
        .await
        .assert_redirect_to(SETTINGS);
    let paths = ["/", "/post/rye", "/about", "/nowhere"];
    let mut before = Vec::new();
    for path in paths {
        let page = app.get(path).await;
        before.push((head(&page), data_of(&page), page.text().matches("<title>").count()));
    }
    let lists = ["/sitemap.xml", "/llms.txt"];
    let listed = [app.get(lists[0]).await.text(), app.get(lists[1]).await.text()];

    for part in ["header", "footer", "single", "list", "not_found"] {
        let text = json!({ "type": "core/paragraph", "props": { "text": "In the template" } });
        let mut root = vec![text];
        if part == "single" {
            root.push(json!({ "type": "core/content" }));
        }
        let entry = json!({ "title": part, "fields": { "part": part }, "content": { "root": root } });
        let made = ann.api("/content/_template", entry).await;
        ann.act(&made, "publish").await;
    }
    for (path, before) in paths.into_iter().zip(before) {
        let page = app.get(path).await;
        page.assert_see("In the template");
        let now = (head(&page), data_of(&page), page.text().matches("<title>").count());
        assert_eq!(now, before, "{path}");
    }
    for (path, before) in lists.into_iter().zip(listed) {
        assert_eq!(app.get(path).await.text(), before, "{path}");
    }
}

/// A page that is the front page is told as the site, and the list of posts has an address to find.
#[laravel::test]
async fn a_chosen_front_page_is_told_as_the_site(app: Application) {
    let mut ann = ann(&app).await;
    let rye = ann.write("post", "Rye", "Dark and good.").await;
    ann.act(&rye, "publish").await;
    let welcome = ann.write("page", "Welcome", "Come in").await;
    let welcome = ann.act(&welcome, "publish").await;
    let team = json!({ "title": "Team", "parent": welcome["id"] });
    let team = ann.api("/content/page", team).await;
    ann.act(&team, "publish").await;
    let id = welcome["id"].as_str().unwrap();
    ann.post(&format!("/dashboard/entries/{id}/front-page"), &[]).await;

    says(
        &app.get("/").await,
        &["og:type=website", "description=Come in", "canonical=http://localhost/"],
    );
    ann.post(SETTINGS, &[("version", "0"), ("description:en", "Bread and cakes.")])
        .await
        .assert_redirect_to(SETTINGS);
    let front = app.get("/").await;
    front.assert_see("<title>Welcome · The Shop</title>");
    says(&front, &["description=Bread and cakes.", "og:title=Welcome"]);
    let data = data_of(&front).unwrap();
    let kinds: Vec<_> = data["@graph"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| &one["@type"])
        .collect();
    assert_eq!(kinds, ["WebPage", "WebSite"]);
    assert_eq!(data["@graph"][1]["description"], "Bread and cakes.");
    // What somebody wrote for this page comes first.
    edit(
        &mut ann,
        &welcome,
        json!([set("search_description", "Come in, it is open.")]),
    )
    .await;
    says(&app.get("/").await, &["description=Come in, it is open."]);

    let posts = app.get("/post").await;
    says(&posts, &["og:title=Posts", "canonical=http://localhost/post"]);
    assert!(!head(&posts).iter().any(|said| said.starts_with("description=")));
    let data = data_of(&posts).unwrap();
    assert_eq!(
        (&data["@type"], &data["isPartOf"]["url"]),
        (&json!("CollectionPage"), &json!("http://localhost/"))
    );

    // Each address once.
    let xml = app.get("/sitemap.xml").await.text();
    let mut all = locations(&xml);
    all.sort_unstable();
    assert_eq!(
        all,
        ["/", "/post", "/post/rye", "/welcome/team"].map(|path| format!("{SITE}{path}"))
    );
    // The site is the first step to a page under it, and is there once.
    let data = data_of(&app.get("/welcome/team").await).unwrap();
    let steps = data["@graph"][1]["itemListElement"].as_array();
    assert!(steps.is_none_or(|steps| steps.len() == 2), "{data}");

    // An address from before leads to the front page in one step, and so does one that a link still says.
    edit(&mut ann, &welcome, json!([{ "do": "set_slug", "slug": "hello" }])).await;
    app.get("/welcome")
        .await
        .assert_status(301)
        .assert_header("location", "/");
    app.get("/hello")
        .await
        .assert_status(301)
        .assert_header("location", "/");
    let lead = ann.get("/dashboard/leads?at=/welcome").await.json();
    assert_eq!(lead["at"]["name"], "Welcome");

    // Kept out of search engines, it's in no list, and the posts still are.
    edit(&mut ann, &welcome, json!([set("search_hidden", true)])).await;
    app.get("/").await.assert_ok().assert_header("x-robots-tag", "noindex");
    let xml = app.get("/sitemap.xml").await.text();
    assert!(!locations(&xml).contains(&"http://localhost/"), "{xml}");
    assert!(locations(&xml).contains(&"http://localhost/post"), "{xml}");
}

/// The settings show the front page as others get it, whatever is there.
#[laravel::test]
async fn the_settings_show_the_front_page_as_others_get_it(app: Application) {
    let mut ann = ann(&app).await;
    let both = |title: &str, text: &str| (title.to_owned(), text.to_owned());
    let same = async |ann: &mut Browser<'_>, title: &str, text: &str| {
        assert_eq!(looks(&ann.get(SETTINGS).await), both(title, text));
        assert_eq!(told(&app.get("/").await), both(title, text));
    };
    // Before there is anything to see, the site only says that it's running.
    let rye = ann.write("post", "Rye", "Dark and good.").await;
    ann.act(&rye, "publish").await;
    same(&mut ann, "The Shop", "No description yet.").await;

    let welcome = ann.write("page", "Welcome", "Come in").await;
    let welcome = ann.act(&welcome, "publish").await;
    let id = welcome["id"].as_str().unwrap();
    same(&mut ann, "The Shop", "No description yet.").await;
    ann.post(&format!("/dashboard/entries/{id}/front-page"), &[]).await;
    same(&mut ann, "Welcome · The Shop", "Come in").await;

    ann.post(SETTINGS, &[("version", "0"), ("description:en", "Bread and cakes.")])
        .await
        .assert_redirect_to(SETTINGS);
    same(&mut ann, "Welcome · The Shop", "Bread and cakes.").await;
    // What couldn't be saved is shown as it would be.
    let late = [("version", "0"), ("description:en", "Bread only.")];
    let page = ann.post(SETTINGS, &late).await;
    assert_eq!(looks(&page), both("Welcome · The Shop", "Bread only."));

    edit(
        &mut ann,
        &welcome,
        json!([
            set("search_title", "Fresh bread every day"),
            set("search_description", "Come in, it is open."),
        ]),
    )
    .await;
    same(&mut ann, "Fresh bread every day", "Come in, it is open.").await;
}
