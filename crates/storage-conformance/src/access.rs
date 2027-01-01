//! Users, roles and what they may do (record 0002, decision 5; record 0006, decision 25).

use std::collections::BTreeSet;

use componentor_core::access::roles::{self, ADMINISTRATOR, Role};
use componentor_core::access::users::{self, NewUser, Standing, change_role, may_give};
use componentor_core::ports::Storage;
use componentor_core::{Actor, ChangeSet, Error, Id, Kind, Query, Record, Result, Scalar};

use crate::{World, apply, stored};

/// A site with roles, whose users come and go.
#[derive(Debug)]
pub struct Team<'a, S> {
    world: World,
    storage: &'a S,
}

impl<'a, S: Storage> Team<'a, S> {
    /// The roles of a new site, and nobody yet.
    pub async fn start(storage: &'a S) -> Self {
        let world = World::default();
        let mut builder = world.builder();
        roles::install(storage, &mut builder)
            .await
            .expect("the roles are valid");
        apply(storage, &builder.build()).await;
        Self { world, storage }
    }

    async fn role(&self, name: &str) -> Role {
        roles::find(self.storage, name).await.expect("the role exists")
    }

    async fn adding(&self, email: &str, role: &str) -> (Id, ChangeSet) {
        let id = self.world.id();
        let mut builder = self.world.builder();
        let new = NewUser {
            id,
            name: "Someone",
            email,
        };
        let role = self.role(role).await;
        users::add(self.storage, &mut builder, new, role.id)
            .await
            .expect("the user is valid");
        (id, builder.build())
    }

    /// Add someone with an address of their own.
    async fn join(&self, role: &str) -> Id {
        let (id, changes) = self.adding(&format!("{}@example.com", self.world.id()), role).await;
        apply(self.storage, &changes).await;
        id
    }

    async fn access(&self, user: Id) -> Standing {
        Standing::of(self.storage, user).await.expect("the roles load")
    }

    async fn changing(&self, by: Id, user: Id, role: &str) -> Result<ChangeSet> {
        let access = self.access(by).await;
        let mut builder = self.world.builder_for(Actor::user(by));
        change_role(self.storage, &mut builder, &access, user, role).await?;
        Ok(builder.build())
    }

    async fn removing(&self, by: Id, user: Id) -> Result<ChangeSet> {
        let access = self.access(by).await;
        let mut builder = self.world.builder_for(Actor::user(by));
        users::remove(self.storage, &mut builder, &access, user).await?;
        Ok(builder.build())
    }

    /// Two administrators, and nobody else with that role.
    async fn two(&self) -> [Id; 2] {
        let two = [self.join(ADMINISTRATOR).await, self.join(ADMINISTRATOR).await];
        for other in self.with_the_role().await {
            if !two.contains(&other) {
                let changes = self.removing(two[0], other).await.expect("two are left");
                apply(self.storage, &changes).await;
            }
        }
        two
    }

    async fn with_the_role(&self) -> Vec<Id> {
        let role = self.role(ADMINISTRATOR).await.id;
        let query = Query::new(Kind::UserRole).column_eq("role_id", Scalar::Id(role));
        let rows = self
            .storage
            .query(&query.limit(50))
            .await
            .expect("the roles load")
            .records;
        rows.iter()
            .map(|row| match row.get("user_id") {
                Some(Scalar::Id(user)) => *user,
                other => panic!("a role without a user: {other:?}"),
            })
            .collect()
    }

    /// How many administrators the site has.
    pub async fn administrators(&self) -> usize {
        self.with_the_role().await.len()
    }

    /// Two changesets that take the role of administrator from each other's makers.
    pub async fn demoting_each_other(&self) -> [ChangeSet; 2] {
        let [one, two] = self.two().await;
        [
            self.changing(one, two, "editor").await.expect("one is left"),
            self.changing(two, one, "subscriber").await.expect("one is left"),
        ]
    }

    /// Two changesets that remove each other's makers.
    pub async fn removing_each_other(&self) -> [ChangeSet; 2] {
        let [one, two] = self.two().await;
        [
            self.removing(one, two).await.expect("one is left"),
            self.removing(two, one).await.expect("one is left"),
        ]
    }

    /// Two administrators who each count on the other, and leave the role or the site.
    pub async fn both_step_down(&self) -> [ChangeSet; 2] {
        let [one, two] = self.two().await;
        [
            self.changing(one, one, "editor").await.expect("one is left"),
            self.removing(two, two).await.expect("one is left"),
        ]
    }
}

fn names(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Five roles, where each may do what the one below it may, and more.
pub async fn a_new_site_has_the_familiar_roles<S: Storage>(storage: &S) {
    let team = Team::start(storage).await;
    let all = roles::list(storage).await.unwrap();
    let found: Vec<_> = all.iter().map(|role| role.name.as_str()).collect();
    assert_eq!(
        found,
        ["administrator", "editor", "author", "contributor", "subscriber"]
    );
    for pair in all.windows(2) {
        assert!(pair[0].capabilities.is_superset(&pair[1].capabilities), "{pair:?}");
    }
    let expected = [
        ("subscriber", "read", "edit_posts"),
        ("contributor", "edit_posts", "publish_posts"),
        ("author", "publish_posts", "edit_others_posts"),
        ("editor", "edit_others_posts", "manage_options"),
        ("editor", "publish_pages", "list_users"),
    ];
    for (role, may, may_not) in expected {
        let access = team.access(team.join(role).await).await;
        assert!(access.has(may) && !access.has(may_not), "{access:?}");
        access.require(may).unwrap();
        assert!(matches!(access.require(may_not), Err(Error::NotAllowed(_))));
    }

    // A site gets them once.
    let mut builder = team.world.builder();
    roles::install(storage, &mut builder).await.unwrap();
    let again = storage.apply(&builder.build()).await;
    assert!(matches!(again, Err(Error::Duplicate { .. })), "{again:?}");
}

/// Whatever they had before, and also when nothing changes.
pub async fn a_user_has_one_role_after_a_change<S: Storage>(storage: &S) {
    let team = Team::start(storage).await;
    let admin = team.join(ADMINISTRATOR).await;
    let user = team.join("author").await;
    for role in ["editor", "editor", "subscriber", ADMINISTRATOR, "author"] {
        let changes = team.changing(admin, user, role).await.unwrap();
        storage.apply(&changes).await.unwrap();
        assert_eq!(team.access(user).await.roles, names(&[role]));
    }

    // Someone who was given two, as an import may do.
    let extra = Record::new(Kind::UserRole, team.world.id())
        .with("user_id", Scalar::Id(user))
        .with("role_id", Scalar::Id(team.role("editor").await.id));
    team.world.insert(storage, extra).await;
    assert_eq!(team.access(user).await.roles, names(&["author", "editor"]));
    for role in ["editor", "contributor"] {
        apply(storage, &team.changing(admin, user, role).await.unwrap()).await;
        assert_eq!(team.access(user).await.roles, names(&[role]));
    }

    let unknown = team.changing(admin, user, "emperor").await;
    assert_eq!(unknown.err(), Some(Error::NotFound));
    let nobody = team.changing(admin, team.world.id(), "editor").await;
    assert_eq!(nobody.err(), Some(Error::NotFound));
}

/// Neither by their own hand nor by anyone else's.
pub async fn the_last_administrator_stays<S: Storage>(storage: &S) {
    let team = Team::start(storage).await;
    let admin = team.join(ADMINISTRATOR).await;
    team.join("editor").await;
    assert_eq!(
        team.changing(admin, admin, "editor").await.err(),
        Some(Error::LastAdministrator)
    );
    assert_eq!(team.removing(admin, admin).await.err(), Some(Error::LastAdministrator));
    apply(storage, &team.changing(admin, admin, ADMINISTRATOR).await.unwrap()).await;

    let second = team.join(ADMINISTRATOR).await;
    apply(storage, &team.removing(admin, admin).await.unwrap()).await;
    assert_eq!(team.administrators().await, 1);
    assert_eq!(
        team.changing(second, second, "author").await.err(),
        Some(Error::LastAdministrator)
    );
    assert_eq!(team.access(admin).await.roles, BTreeSet::new());
}

/// A role that may promote users, but not everything else, can't be used to climb.
pub async fn nobody_gives_more_than_they_have<S: Storage>(storage: &S) {
    let team = Team::start(storage).await;
    let admin = team.join(ADMINISTRATOR).await;
    let editor = team.join("editor").await;
    let author = team.join("author").await;
    for user in [admin, editor, author] {
        for changes in [
            team.changing(editor, user, "subscriber").await,
            team.removing(editor, user).await,
        ] {
            assert!(matches!(changes, Err(Error::NotAllowed(_))), "{changes:?}");
        }
    }

    // A role of the site's own: editors who also run the team.
    let lead = Record::new(Kind::Role, team.world.id())
        .with("name", Scalar::Text("lead".into()))
        .with("label", Scalar::Text("Lead".into()));
    let lead = team.world.insert(storage, lead).await.id;
    let mut may = team.role("editor").await.capabilities;
    may.extend(names(&["list_users", "create_users", "promote_users", "delete_users"]));
    for capability in may {
        let row = Record::new(Kind::RoleCapability, team.world.id())
            .with("role_id", Scalar::Id(lead))
            .with("capability", Scalar::Text(capability));
        team.world.insert(storage, row).await;
    }
    let lead = team.join("lead").await;
    let access = team.access(lead).await;
    for role in ["lead", "editor", "author"] {
        assert_eq!(may_give(storage, &access, role).await.unwrap().name, role);
        apply(storage, &team.changing(lead, author, role).await.unwrap()).await;
    }
    let refused = [
        may_give(storage, &access, ADMINISTRATOR).await.err(),
        team.changing(lead, author, ADMINISTRATOR).await.err(),
        team.changing(lead, lead, ADMINISTRATOR).await.err(),
        team.changing(lead, admin, "editor").await.err(),
        team.removing(lead, admin).await.err(),
    ];
    for error in refused {
        assert!(matches!(error, Some(Error::NotAllowed(_))), "{error:?}");
    }
}

/// A content type is made right after it was read what somebody may do. They still may give what they have.
pub async fn a_new_content_type_takes_nothing_from_whoever_gives_a_role<S: Storage>(storage: &S) {
    let team = Team::start(storage).await;
    let (admin, other) = (team.join(ADMINISTRATOR).await, team.join(ADMINISTRATOR).await);
    let (editor, author) = (team.join("editor").await, team.join("author").await);
    let (admins, editors) = (team.access(admin).await, team.access(editor).await);
    for role in [ADMINISTRATOR, "editor"] {
        let row = Record::new(Kind::RoleCapability, team.world.id())
            .with("role_id", Scalar::Id(team.role(role).await.id))
            .with("capability", Scalar::Text("edit_trips".into()));
        team.world.insert(storage, row).await;
    }
    for role in [ADMINISTRATOR, "editor", "author"] {
        assert_eq!(may_give(storage, &admins, role).await.unwrap().name, role);
    }
    let mut builder = team.world.builder_for(Actor::user(admin));
    change_role(storage, &mut builder, &admins, author, "editor")
        .await
        .unwrap();
    users::remove(storage, &mut builder, &admins, other).await.unwrap();
    // It gives nobody more than their own roles do.
    let refused = may_give(storage, &editors, ADMINISTRATOR).await.err();
    assert!(matches!(refused, Some(Error::NotAllowed(_))), "{refused:?}");
}

/// What people wrote keeps its author, and their address can be used again.
pub async fn whoever_wrote_something_leaves_only_a_name<S: Storage>(storage: &S) {
    let team = Team::start(storage).await;
    let admin = team.join(ADMINISTRATOR).await;
    let quiet = team.join("author").await;
    apply(storage, &team.removing(admin, quiet).await.unwrap()).await;
    assert_eq!(storage.load(Kind::User, quiet).await.unwrap(), None);

    let (writer, changes) = team.adding("writer@example.com", "author").await;
    apply(storage, &changes).await;
    let mut post = team.world.post("Hello", "hello");
    post.author_id = Some(writer);
    team.world.insert(storage, post.to_record()).await;
    apply(storage, &team.removing(admin, writer).await.unwrap()).await;
    let left = stored(storage, Kind::User, writer).await;
    let is = |name: &str, text: &str| left.get(name) == Some(&Scalar::Text(text.into()));
    assert!(
        is("display_name", "Someone") && is("status", users::REMOVED),
        "{left:?}"
    );
    assert!(
        is("email", &writer.to_string()) && is("login", &writer.to_string()),
        "{left:?}"
    );
    assert_eq!(team.access(writer).await.roles, BTreeSet::new());
    for again in [
        team.removing(admin, writer).await,
        team.changing(admin, writer, "editor").await,
    ] {
        assert_eq!(again.err(), Some(Error::NotFound));
    }

    let (again, changes) = team.adding("writer@example.com", "editor").await;
    apply(storage, &changes).await;
    assert_ne!(again, writer);
}

/// The names that nobody signs in with differ too.
pub async fn two_users_do_not_share_an_address<S: Storage>(storage: &S) {
    let team = Team::start(storage).await;
    let (first, changes) = team.adding("ann@example.com", "author").await;
    apply(storage, &changes).await;
    let (_, changes) = team.adding("ann@example.com", "author").await;
    let error = storage.apply(&changes).await.err();
    assert!(
        matches!(error, Some(Error::Duplicate { kind: "user", .. })),
        "{error:?}"
    );

    let (second, changes) = team.adding("ann@example.org", "author").await;
    apply(storage, &changes).await;
    let login = async |user| stored(storage, Kind::User, user).await.get("login").cloned();
    assert_eq!(login(first).await, Some(Scalar::Text("ann".into())));
    assert_eq!(login(second).await, Some(Scalar::Text("ann-2".into())));
}

/// Whoever loses their role a moment before their own change is written changes nothing.
pub async fn a_change_waits_for_nobody_who_lost_the_right<S: Storage>(storage: &S) {
    let team = Team::start(storage).await;
    let [one, two] = team.two().await;
    team.join(ADMINISTRATOR).await;
    let user = team.join("author").await;
    let late = [
        team.changing(two, user, ADMINISTRATOR).await.unwrap(),
        team.removing(two, user).await.unwrap(),
    ];
    apply(storage, &team.changing(one, two, "editor").await.unwrap()).await;
    for changes in late {
        let error = storage.apply(&changes).await.err();
        assert!(matches!(error, Some(Error::Conflict { .. })), "{error:?}");
    }
    assert_eq!(team.access(user).await.roles, names(&["author"]));
}
