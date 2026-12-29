//! What a site has, for someone who is about to work with it, and making another content type.

use std::collections::BTreeSet;

use serde_json::{Value as Json, json};

use super::input::NewType;
use super::{Content, Host};
use crate::access::{Access, Action, Caller, PictureSubject, Subject, roles};
use crate::changeset::conflict;
use crate::content::{FieldGroup, Language, PostType, all, field_group, fields, language, post_type, template};
use crate::ports::Storage;
use crate::record::{Kind, Scalar};
use crate::schema::{CONTENT, Field, Location};
use crate::{Error, Filter, Guard, LanguageTag, Query, Result, Target, visitors};

/// A content type, with what the caller may do with new entries of it.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeView {
    /// The type.
    pub ty: PostType,
    /// Its fields, besides the page.
    pub fields: Vec<Field>,
    /// Whether the caller may make entries of it.
    pub may_create: bool,
}

impl TypeView {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "name": self.ty.name,
            "label": self.ty.label,
            "hierarchical": self.ty.hierarchical,
            "fields": self.fields.iter().map(Field::to_json).collect::<Json>(),
            "may_create": self.may_create,
        })
    }
}

/// What a site has.
#[derive(Debug, Clone, PartialEq)]
pub struct SiteView {
    /// Its main language.
    pub main_language: LanguageTag,
    /// All its languages.
    pub languages: Vec<Language>,
    /// Its content types that people work with.
    pub types: Vec<TypeView>,
    /// Whether the caller may make another content type.
    pub may_create_types: bool,
    /// Whether the caller may publish at all. For one entry, its `allowed` says.
    pub may_publish: bool,
    /// The two switches that let an AI tool publish: the site's own, and the connection's. `None` for a person.
    pub publishing_switches: Option<(bool, bool)>,
    /// Whether the caller may move entries to the trash. For one entry, its `allowed` says.
    pub may_trash: bool,
    /// Whether the caller may upload pictures.
    pub may_upload: bool,
    /// What templates have, for whoever may work on them.
    pub templates: Option<TypeView>,
}

impl SiteView {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut json = json!({
            "main_language": self.main_language.as_str(),
            "languages": self
                .languages
                .iter()
                .map(|language| json!({
                    "tag": language.tag.as_str(),
                    "name": language.name,
                    "tone": language.tone,
                    "visible": language.visible,
                }))
                .collect::<Json>(),
            "types": self.types.iter().map(TypeView::to_json).collect::<Json>(),
            "may_create_types": self.may_create_types,
            "may_publish": self.may_publish,
            "may_trash": self.may_trash,
            "may_upload": self.may_upload,
        });
        json["templates"] = self.templates.as_ref().map(TypeView::to_json).into();
        if let Some((site, connection)) = self.publishing_switches {
            json["publishing_is_on"] = json!({ "for_the_site": site, "for_this_connection": connection });
        }
        json
    }
}

impl<S: Storage, H: Host> Content<'_, S, H> {
    /// The languages and content types of the site, and what the caller may do.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not read.
    pub async fn site(&self, caller: &Caller) -> Result<SiteView> {
        let access = self.access(caller).await?;
        access.check(Action::Find, &Subject::of_type("post"))?;
        let (mut types, mut templates) = (Vec::new(), None);
        for ty in post_type::list(self.storage).await? {
            if ty.name == template::TYPE && access.check(Action::Edit, &Subject::of_type(template::TYPE)).is_ok() {
                templates = Some(self.view_type(&access, ty).await?);
            } else if !ty.hidden {
                types.push(self.view_type(&access, ty).await?);
            }
        }
        let may = |action| {
            let mut mine = types.iter().map(|view| Subject {
                author: Some(access.user()),
                ..Subject::of_type(&view.ty.name)
            });
            mine.any(|subject| access.check(action, &subject).is_ok())
        };
        Ok(SiteView {
            main_language: language::main(self.storage).await?,
            languages: language::list(self.storage).await?,
            may_create_types: access.check(Action::CreateType, &Subject::of_type("")).is_ok(),
            may_publish: may(Action::Publish),
            publishing_switches: access.publishing_switches(),
            may_trash: may(Action::Trash),
            may_upload: access
                .check_picture(Action::UploadPicture, PictureSubject::default())
                .is_ok(),
            templates,
            types,
        })
    }

    async fn view_type(&self, access: &Access, ty: PostType) -> Result<TypeView> {
        let mut fields = fields::of(self.storage, &Location::PostType(ty.name.clone())).await?.0;
        fields.retain(|field| field.name != CONTENT);
        Ok(TypeView {
            may_create: access.check(Action::Create, &Subject::of_type(&ty.name)).is_ok(),
            fields,
            ty,
        })
    }

    /// Make a content type with its fields. The built-in roles may work with it as they do with posts.
    ///
    /// Its name is a part of addresses and of what the roles may do, so it can't be one that means something
    /// already.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::Invalid`] when the name can't be used or
    /// a field is wrong.
    pub async fn create_type(&self, caller: &Caller, new: &NewType) -> Result<TypeView> {
        let access = self.access(caller).await?;
        access.check(Action::CreateType, &Subject::of_type(&new.name))?;
        let taken = |what: &str| Error::Invalid(format!("`{}` can't be the name of a content type: {what}", new.name));

        let mut builder = self.builder(access.actor(), &[])?;
        let id = builder.new_id()?;
        let record = post_type::new_record(id, &new.name, &new.label, new.hierarchical)?;
        if post_type::list(self.storage)
            .await?
            .iter()
            .any(|ty| ty.name == new.name)
        {
            return Err(taken("there is one with that name already"));
        }
        if visitors::reserved(self.storage).await?.contains(&new.name) {
            return Err(taken("the site has something else with it"));
        }
        // A type called `others_post` would give its authors the right to `edit_others_posts`.
        let mut known: BTreeSet<String> = BTreeSet::new();
        for role in roles::list(self.storage).await? {
            known.extend(role.capabilities);
        }
        for (role, _) in roles::BUILT_IN {
            known.extend(roles::general(role).iter().map(|name| (*name).to_owned()));
        }
        if roles::for_type(roles::ADMINISTRATOR, &new.name)
            .iter()
            .any(|capability| known.contains(capability))
        {
            return Err(taken("a right on this site is called the same"));
        }
        // Its entries are at `/name/…`, where this page and those under it are.
        let page = Query::new(Kind::Post)
            .column_eq("type", Scalar::Text("page".into()))
            .column_eq("slug", Scalar::Text(new.name.clone()))
            .filter(Filter::IsNull(Target::Column("parent_id".into())));
        if !self.storage.query(&page.clone().limit(1)).await?.records.is_empty() {
            return Err(taken("a page has this address"));
        }
        let types = all(self.storage, Query::new(Kind::PostType)).await?;
        if types.len() >= post_type::MOST {
            return Err(Error::Invalid(format!(
                "a site has at most {} content types of its own",
                post_type::MOST
            )));
        }

        builder.require(Guard::new(page, Vec::new(), conflict(Kind::PostType, id)))?;
        builder.insert(record)?;
        roles::add_type(self.storage, &mut builder, &new.name).await?;
        if !new.fields.is_empty() {
            let mut group = FieldGroup::new(builder.new_id()?, &new.name, &new.label);
            group.locations = vec![Location::PostType(new.name.clone())];
            group.fields.clone_from(&new.fields);
            field_group::create(self.storage, &mut builder, group).await?;
        }
        builder.does(id, Action::CreateType.as_str());
        match self.storage.apply(&builder.build()).await {
            Err(Error::Duplicate { .. }) => return Err(taken("the site has one with it already")),
            result => result?,
        };
        let ty = post_type::find(self.storage, &new.name).await?;
        // The roles have changed.
        let access = self.access(caller).await?;
        self.view_type(&access, ty).await
    }
}
