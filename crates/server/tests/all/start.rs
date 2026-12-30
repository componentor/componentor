use std::process::{Command, Stdio};

use app::start::words;
use laravel::testing::prelude::*;

use crate::backup::files_in;
use crate::support::*;

#[laravel::test]
async fn a_new_site_says_it_runs_and_is_empty(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_header_contains("content-type", "text/html")
        .assert_see("This site is running.")
        .assert_see("It has no content yet.");
}

#[laravel::test]
async fn unknown_paths_are_a_real_404(app: Application) {
    app.get("/no-such-page")
        .await
        .assert_status(404)
        .assert_see("This address has no page.");
}

/// Whoever runs this server gets none of our website: nothing that tracks, sells or phones home.
#[laravel::test]
async fn the_pages_are_private_to_whoever_runs_them(app: Application) {
    for path in ["/", "/no-such-page"] {
        let page = app.get(path).await;
        let policy = page.header("content-security-policy").unwrap_or_default().to_owned();
        assert!(policy.starts_with("default-src 'none';"), "{policy}");
        assert!(!policy.contains("http") && !policy.contains("unsafe"), "{policy}");
        page.assert_header_contains("x-robots-tag", "noindex")
            .assert_header_missing("set-cookie")
            .assert_see(r#"<meta name="robots" content="noindex">"#)
            .assert_dont_see("<script")
            .assert_dont_see("http://")
            .assert_dont_see("https://")
            .assert_dont_see("componentor.com")
            // The policy blocks inline styles, so markup must not rely on them.
            .assert_dont_see(" style=");
    }
    for path in ["/ga.js", "/download", "/llms.txt", "/sitemap.xml"] {
        app.get(path).await.assert_status(404);
    }
}

/// Laravel serves whatever is in `public/` when no route matches. Every file must have our route
/// instead, because the released server has no such folder.
#[laravel::test]
async fn every_public_file_is_built_in(app: Application) {
    for (path, content_type, cache) in [
        ("/start.css", "text/css", "no-cache"),
        ("/fonts/instrument-sans.woff2", "font/woff2", "immutable"),
        ("/fonts/OFL.txt", "text/plain", "max-age=3600"),
    ] {
        app.get(path)
            .await
            .assert_ok()
            .assert_header_contains("content-type", content_type)
            .assert_header_contains("cache-control", cache);
    }
    let public = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("public");
    let count = |folder: std::path::PathBuf| std::fs::read_dir(folder).unwrap().count();
    // `start.css` and the `fonts` folder, and the two files in it.
    assert_eq!((count(public.clone()), count(public.join("fonts"))), (2, 2));
}

/// Browsers remember this header for a year, so it must never reach a local site, or one that may go back.
#[laravel::test]
async fn browsers_are_told_to_keep_to_https_only_in_production(local: Application) {
    const HEADER: &str = "strict-transport-security";
    local.get("/").await.assert_header_missing(HEADER);

    let with = |env, url, setting: &[(&str, &str)]| {
        app::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .with_envs([("APP_ENV", env), ("APP_URL", url), ("APP_DEBUG", "false")])
            .with_envs(setting.iter().copied())
            .create()
    };
    let (live, on) = ("https://shop.example", [("STRICT_TRANSPORT_SECURITY", "true")]);
    for setting in [&[][..], &on] {
        let app = with("production", live, setting);
        for path in ["/start.css", "/dashboard/parts.css", "/api/v1/status"] {
            let answer = app.get(path).header("host", "shop.example").await;
            answer.assert_header(HEADER, "max-age=31536000");
        }
    }
    let off = [("STRICT_TRANSPORT_SECURITY", "false")];
    for (env, url, setting) in [
        ("production", "http://shop.example", &on[..]),
        ("local", live, &on),
        ("production", live, &off),
    ] {
        with(env, url, setting)
            .get("/start.css")
            .header("host", "shop.example")
            .await
            .assert_ok()
            .assert_header_missing(HEADER);
    }
}

/// Somebody who has just started the site opens `127.0.0.1`, or a server by its number.
#[tokio::test]
async fn another_address_than_the_sites_own_is_explained() {
    let site = |url: &str| {
        app::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .with_envs([("APP_ENV", "production"), ("APP_URL", url), ("APP_DEBUG", "false")])
            .create()
    };
    const ASKED: &str = "evil.example";
    let here = site("http://localhost:8000");
    for (language, says) in [
        ("en", "This site has another address"),
        ("nb", "Dette nettstedet har en annen adresse"),
    ] {
        let page = here
            .get("/dashboard")
            .header("host", ASKED)
            .header("accept-language", language)
            .await;
        page.assert_status(400)
            .assert_see(says)
            .assert_see(r#"<a href="http://localhost:8000">"#)
            .assert_see("APP_URL")
            .assert_dont_see(ASKED)
            .assert_dont_see("<script")
            // Those would be refused too.
            .assert_dont_see("/start.css")
            .assert_header_missing("set-cookie");
        let policy = page.header("content-security-policy").unwrap();
        assert!(policy.starts_with("default-src 'none'; style-src 'sha256-") && !policy.contains("unsafe"));
    }
    here.get("/start.css")
        .header("host", "localhost:8000")
        .await
        .assert_ok();
    // A program gets what it did before.
    here.get("/api/v1/status")
        .header("host", ASKED)
        .header("accept", "application/json")
        .await
        .assert_status(400)
        .assert_header_contains("content-type", "json");

    // A stranger may not learn which site is on this server.
    let public = site("https://shop.example");
    public
        .get("/")
        .header("host", "192.0.2.1")
        .await
        .assert_status(400)
        .assert_see("There is no site at this address")
        .assert_see("APP_URL")
        .assert_dont_see("shop.example")
        .assert_dont_see("192.0.2.1");
}

/// The program as somebody has it who has set up nothing.
fn program(folder: &std::path::Path, arguments: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_componentor-server"));
    command
        .args(arguments)
        .current_dir(folder)
        .env_remove("DATABASE_URL")
        .env_remove("DB_CONNECTION")
        .env("COMPONENTOR_CONTACT", "off")
        .env("APP_BASE_PATH", folder);
    command
}

/// Such as when somebody pastes both lines at once.
#[tokio::test]
async fn a_link_to_a_site_that_has_not_started_is_not_given_and_says_why() {
    let folder = tempfile::tempdir().unwrap();
    let done = run_program(&mut program(folder.path(), &["setup"])).await;
    let said = [done.stdout, done.stderr]
        .map(|text| String::from_utf8(text).unwrap())
        .concat();
    assert_eq!(done.status.code(), Some(1), "{said}");
    assert!(said.contains("The site hasn't started yet"), "{said}");
    for not in ["no such table", "SQL", "http"] {
        assert!(!said.contains(not), "{not}: {said}");
    }
}

#[tokio::test]
async fn help_is_about_componentor_and_begins_with_what_people_need() {
    let folder = tempfile::tempdir().unwrap();
    let version = format!("Componentor {}\n", app::contact::VERSION);
    for ask in ["--help", "-h", "help"] {
        let done = run_program(&mut program(folder.path(), &[ask])).await;
        let said = String::from_utf8(done.stdout).unwrap();
        assert!(done.status.success() && said.starts_with(&version), "{said}");
        for not in ["Laravel", "queue:", "make:", "schema:"] {
            assert!(!said.contains(not), "{not}: {said}");
        }
    }
    // Everything it names is there, and so is all that developers use.
    let all = run_program(&mut program(folder.path(), &["list"])).await;
    let all = String::from_utf8(all.stdout).unwrap();
    for (name, _) in words::COMMANDS.iter().filter(|(name, _)| *name != "restore:settings") {
        assert!(all.contains(&format!("\n  {name} ")), "{name}: {all}");
    }
    assert!(all.contains("queue:work") && all.contains("key:generate"));
    for (name, _) in words::COMMANDS {
        let done = run_program(&mut program(folder.path(), &[name, "--help"])).await;
        assert!(done.status.success() && !done.stdout.is_empty(), "{name}");
    }
    assert_eq!(
        std::fs::read_dir(folder.path()).unwrap().count(),
        0,
        "nobody asked for a site"
    );
}

#[tokio::test]
async fn only_a_port_that_the_site_got_is_remembered() {
    if crate::backup::is_another_database() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let settings = folder.path().join("storage/settings.env");
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let done = run_program(&mut program(folder.path(), &["--port", &port])).await;
    let said = String::from_utf8_lossy(&done.stderr);
    assert!(
        !done.status.success() && said.contains("Another program uses port"),
        "{said}"
    );
    assert!(!std::fs::read_to_string(&settings).unwrap().contains("SERVER_PORT"));

    drop(taken);
    let mut serve = program(folder.path(), &["--port", &port]);
    serve.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut server = start_program(&mut serve).await;
    while !std::fs::read_to_string(&settings)
        .unwrap()
        .contains(&format!("SERVER_PORT={port}\n"))
    {
        assert!(server.try_wait().unwrap().is_none(), "it ended by itself");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    server.kill().unwrap();
    server.wait().unwrap();
}

/// Whoever has got an answer can ask for a link at once. Here, whatever reads the settings waits until this lets it.
#[cfg(unix)]
#[tokio::test]
async fn a_site_that_answers_has_remembered_its_port() {
    use std::io::{Read as _, Write as _};
    use std::os::unix::fs::OpenOptionsExt as _;
    use std::time::Duration;

    if crate::backup::is_another_database() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let (settings, slow) = (folder.path().join("storage/settings.env"), folder.path().join("slow"));
    assert!(Command::new("mkfifo").arg(&slow).status().unwrap().success());
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = free.local_addr().unwrap();
    drop(free);
    let answers = || {
        let Ok(mut site) = std::net::TcpStream::connect(address) else {
            return false;
        };
        site.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
        let _ = write!(site, "GET /up HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        matches!(site.read(&mut [0; 64]), Ok(1..))
    };

    let port = address.port().to_string();
    let mut serve = program(folder.path(), &["--port", &port]);
    serve.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut server = start_program(&mut serve).await;
    // Its settings have been read when it makes the database.
    let database = folder.path().join("storage/app/database.sqlite");
    while !database.exists() {
        assert!(server.try_wait().unwrap().is_none(), "it ended by itself");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let text = std::fs::read_to_string(&settings).unwrap();
    std::fs::rename(&slow, &settings).unwrap();
    let mut reads = loop {
        assert!(!answers(), "it answers, and has not remembered its port");
        let mut open = std::fs::OpenOptions::new();
        // Only once somebody reads it.
        match open
            .write(true)
            .custom_flags(rustix::fs::OFlags::NONBLOCK.bits().cast_signed())
            .open(&settings)
        {
            Ok(file) => break file,
            Err(_) => tokio::time::sleep(Duration::from_millis(5)).await,
        }
    };
    assert!(!answers(), "it answers before it has remembered its port");
    reads.write_all(text.as_bytes()).unwrap();
    drop(reads);
    while !answers() {
        assert!(server.try_wait().unwrap().is_none(), "it ended by itself");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let text = std::fs::read_to_string(&settings).unwrap();
    assert!(text.contains(&format!("SERVER_PORT={port}\n")), "it's remembered");
    server.kill().unwrap();
    server.wait().unwrap();
}

/// Other people on the same computer can't read a site: not the database, what SQLite has beside it, or a backup.
#[cfg(unix)]
#[tokio::test]
async fn what_the_program_makes_is_only_for_its_owner() {
    use std::os::unix::fs::PermissionsExt as _;

    if crate::backup::is_another_database() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let site = folder.path().join("site");
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port().to_string();
    drop(free);
    let mut serve = program(&site, &["--port", &port]);
    serve.current_dir(folder.path());
    serve.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut server = start_program(&mut serve).await;
    // It remembers the port when everything is there and it answers.
    let settings = site.join("storage/settings.env");
    let is_ready = || std::fs::read_to_string(&settings).is_ok_and(|text| text.contains("SERVER_PORT"));
    while !is_ready() {
        assert!(server.try_wait().unwrap().is_none(), "it ended by itself");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let done = run_program(program(&site, &["backup"]).current_dir(folder.path())).await;
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let files = files_in(&site);
    for path in &files {
        let mode = std::fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "{path:?}: {mode:o}");
    }
    for end in ["database.sqlite", "-wal", ".tar"] {
        let is_there = files.iter().any(|path| path.to_string_lossy().ends_with(end));
        assert!(is_there, "{end}: {files:?}");
    }
    assert_eq!(std::fs::metadata(&site).unwrap().permissions().mode() & 0o077, 0);
    server.kill().unwrap();
    server.wait().unwrap();
}

/// How long old copies have been here is counted from the first moment, because many never run for a whole day.
#[tokio::test]
async fn a_server_counts_the_age_of_old_copies_when_it_starts() {
    if crate::backup::is_another_database() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let mut serve = program(folder.path(), &["--port", "0"]);
    serve.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let copies = folder.path().join("storage/app/backups");
    std::fs::create_dir_all(&copies).unwrap();
    let copy = copies.join("before-migrating-000001-20010101-000000-from-0.1.0.tar");
    std::fs::write(&copy, "old").unwrap();
    let mut server = start_program(&mut serve).await;
    let ages = || {
        files_in(folder.path())
            .into_iter()
            .find(|path| path.ends_with("database.sqlite.ages"))
    };
    while ages().is_none() {
        assert!(server.try_wait().unwrap().is_none(), "it ended by itself");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    server.kill().unwrap();
    server.wait().unwrap();
    assert!(copy.exists());
}

#[tokio::test]
async fn settings_can_be_sent_to_the_program() {
    let folder = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let copy = out.path().join("copy.env");
    let text = "APP_KEY=base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\n";
    std::fs::write(&copy, text).unwrap();
    let file = || Stdio::from(std::fs::File::open(&copy).unwrap());
    let done = run_program_with(&mut program(folder.path(), &["restore:settings", "-"]), file()).await;
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    assert_eq!(
        std::fs::read_to_string(folder.path().join("storage/settings.env")).unwrap(),
        text
    );
    let done = run_program(&mut program(
        folder.path(),
        &["restore:settings", copy.to_str().unwrap()],
    ))
    .await;
    assert!(done.status.success());
    let done = run_program(&mut program(folder.path(), &["restore:settings"])).await;
    assert_eq!(done.status.code(), Some(2));

    // One that is too long would lose its end, and nobody would know. The other one was cut off on its way.
    let settings = || std::fs::read_to_string(folder.path().join("storage/settings.env")).unwrap();
    let long = text.to_owned() + &"# More\n".repeat(10_000) + "MAIL_PASSWORD=x\n";
    let binary = [text.as_bytes(), &[0xff, b'\n']].concat();
    for (bytes, says) in [(long.as_bytes(), "longer than 64 KB"), (&binary, "isn't text")] {
        std::fs::write(&copy, bytes).unwrap();
        for from in [
            &["restore:settings", "-"][..],
            &["restore:settings", copy.to_str().unwrap()],
        ] {
            let done = run_program_with(&mut program(folder.path(), from), file()).await;
            let said = String::from_utf8_lossy(&done.stderr);
            assert!(!done.status.success() && said.contains(says), "{said}");
            assert_eq!(settings(), text);
        }
    }
    std::fs::write(&copy, text.to_owned() + "MAIL_PASSWORD=hal").unwrap();
    let done = run_program_with(&mut program(folder.path(), &["restore:settings", "-"]), file()).await;
    let said = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success() && said.contains("no line break"), "{said}");
}

/// The server starts itself again for each picture. That program upgrades nothing, takes no lock, removes nothing that a
/// restore left behind, and doesn't even look for a site.
#[tokio::test]
async fn the_program_for_a_picture_leaves_the_site_alone() {
    use componentor_pictures::worker::{ARGUMENT, OTHER_VERSION};

    let folder = tempfile::tempdir().unwrap();
    let home = folder.path();
    let data = home.join("storage/app");
    std::fs::create_dir_all(&data).unwrap();
    // What a restore left that was stopped halfway: every other command that opens the site removes it.
    std::fs::write(data.join("database.sqlite.restoring"), "half").unwrap();
    let before = files_in(home);
    for (version, ends) in [(app::contact::VERSION, 1), ("0.0.0", OTHER_VERSION)] {
        let mut program = Command::new(env!("CARGO_BIN_EXE_componentor-server"));
        program
            .args([ARGUMENT, version])
            .env_clear()
            .env("HOME", home)
            .env("APP_BASE_PATH", home)
            .current_dir(home);
        // A program that is built to measure coverage writes what it saw where this says, or else in its own folder.
        if let Some(file) = std::env::var_os("LLVM_PROFILE_FILE") {
            program.env("LLVM_PROFILE_FILE", file);
        }
        let done = run_program(&mut program).await;
        assert_eq!(done.status.code(), Some(ends), "{version}");
        assert!(done.stdout.is_empty() && done.stderr.is_empty(), "{version}");
        assert_eq!(files_in(home), before);
    }
}
