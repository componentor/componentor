//! The test suite every [`Storage`] adapter must pass, on every database (record 0002,
//! decision 19).
//!
//! Each public function in [`cases`], [`languages`], [`terms`], [`fields`], [`access`], [`operations`],
//! [`rows`], [`marks`], [`library`], [`pictures`], [`picture_tools`] and [`ai_tools`] is one test. It takes an adapter over an empty,
//! migrated database and panics when the adapter breaks the port's contract. An adapter's own tests call
//! every case, so that each one shows up by name:
//!
//! ```ignore
//! componentor_storage_conformance::for_each_case!(my_test_macro);
//! componentor_storage_conformance::for_each_language_case!(my_test_macro);
//! componentor_storage_conformance::for_each_term_case!(my_test_macro);
//! componentor_storage_conformance::for_each_field_case!(my_test_macro);
//! componentor_storage_conformance::for_each_access_case!(my_test_macro);
//! componentor_storage_conformance::for_each_design_case!(my_test_macro);
//! componentor_storage_conformance::for_each_operation_case!(my_test_macro);
//! componentor_storage_conformance::for_each_row_case!(my_test_macro);
//! componentor_storage_conformance::for_each_type_case!(my_test_macro);
//! componentor_storage_conformance::for_each_mark_case!(my_test_macro);
//! componentor_storage_conformance::for_each_library_case!(my_test_macro);
//! componentor_storage_conformance::for_each_picture_case!(my_test_macro);
//! componentor_storage_conformance::for_each_picture_tool_case!(my_test_macro);
//! componentor_storage_conformance::for_each_ai_tool_case!(my_test_macro);
//! ```
//!
//! The suite depends on the core only, so it also builds for the browser.
#![forbid(unsafe_code)]

pub mod access;
pub mod addresses;
pub mod ai_tools;
mod approved;
pub mod cases;
pub mod design;
pub mod fields;
pub mod languages;
pub mod library;
pub mod marks;
pub mod menus;
pub mod operations;
pub mod picture_tools;
pub mod pictures;
pub mod races;
pub mod rows;
pub mod saves;
pub mod templates;
pub mod terms;
pub mod types;

use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

use componentor_core::content::Post;
use componentor_core::operations::Host;
use componentor_core::page::{Elements, Page};
use componentor_core::ports::{Applied, Clock, Rng, Storage};
use componentor_core::{
    Actor, ChangeSet, ChangeSetBuilder, Hlc, HlcClock, Id, Kind, NodeId, Record, Result, Timestamp,
};
use serde_json::{Value as Json, json};

/// How often a test starts over that does things in any order. The same things happen in every run, and which rules hold for
/// them has nothing to do with the database. All the tests may ask MySQL at most a million things (`budget.rs` in
/// `crates/migrations`), so there it's half. Fewer don't meet everything that can happen.
pub(crate) fn rounds(usually: usize) -> usize {
    let is_mysql = std::env::var("DATABASE_URL").is_ok_and(|url| url.starts_with("mysql"));
    if is_mysql { usually.div_ceil(2) } else { usually }
}

/// Calls `$callback!(name)` for every case in [`cases`].
#[macro_export]
macro_rules! for_each_case {
    ($callback:ident) => {
        $callback!(every_kind_round_trips);
        $callback!(a_missing_record_is_none);
        $callback!(a_post_is_created_read_updated_and_deleted);
        $callback!(values_survive_exactly);
        $callback!(a_stale_update_is_a_conflict_and_writes_nothing);
        $callback!(a_stale_delete_is_a_conflict);
        $callback!(a_taken_id_is_a_conflict);
        $callback!(a_taken_unique_value_is_a_duplicate);
        $callback!(one_of_many_that_is_taken_is_named);
        $callback!(a_failing_write_undoes_the_whole_changeset);
        $callback!(the_change_log_is_ordered_and_read_by_position);
        $callback!(every_write_keeps_a_revision);
        $callback!(ids_sort_by_creation_time_in_the_database);
        $callback!(pages_cover_every_record_once);
        $callback!(pages_of_very_long_records_are_in_order);
        $callback!(filters_on_columns_and_fields);
        $callback!(some_columns_are_read_without_the_rest);
        $callback!(what_is_large_is_read_in_order);
        $callback!(what_is_deep_is_kept_and_found);
        $callback!(text_compares_exactly);
        $callback!(large_changesets_are_written_whole);
        $callback!(history_is_read_without_snapshots_and_by_number);
        $callback!(revisions_are_read_several_at_once);
        $callback!(a_superseded_revision_is_gone);
        $callback!(the_log_knows_what_was_superseded);
        $callback!(the_log_is_read_by_actor_and_by_action);
        $callback!(the_log_is_read_by_who_what_and_when);
        $callback!(filters_on_drafts_and_parts_of_texts);
    };
}

/// Calls `$callback!(name)` for every case in [`languages`].
#[macro_export]
macro_rules! for_each_language_case {
    ($callback:ident) => {
        $callback!(a_site_starts_with_one_language);
        $callback!(the_main_language_changes_without_moving_content);
        $callback!(choosing_and_hiding_a_language_at_once_is_a_conflict);
        $callback!(languages_do_not_share_tags_or_addresses);
        $callback!(deleting_a_language_trashes_its_entries);
        $callback!(a_group_has_one_post_per_language);
        $callback!(a_slug_is_unique_in_its_place);
        $callback!(the_trash_frees_a_slug);
        $callback!(shared_fields_change_everywhere_or_nowhere);
        $callback!(a_changed_field_group_stops_a_save_that_read_the_old_one);
        $callback!(texts_of_other_things_are_kept_per_language);
        $callback!(translations_remember_where_they_came_from);
        $callback!(any_series_of_edits_keeps_the_rules);
    };
}

/// Calls `$callback!(name)` for every case in [`terms`].
#[macro_export]
macro_rules! for_each_term_case {
    ($callback:ident) => {
        $callback!(terms_need_their_taxonomy);
        $callback!(terms_have_a_version_per_language);
        $callback!(no_term_is_under_itself);
        $callback!(no_post_is_under_itself);
        $callback!(posts_have_terms);
        $callback!(entries_that_belong_together_share_a_language);
        $callback!(entries_from_before_the_rule_about_languages_stay);
        $callback!(the_posts_of_a_term_are_listed_in_order);
        $callback!(any_series_of_moves_leaves_a_tree);
    };
}

/// Calls `$callback!(name)` for every case in [`fields`].
#[macro_export]
macro_rules! for_each_field_case {
    ($callback:ident) => {
        $callback!(values_are_checked_on_every_way_in);
        $callback!(a_change_of_one_field_is_only_that);
        $callback!(publishing_needs_what_is_required);
        $callback!(changing_a_definition_loses_nothing);
        $callback!(field_groups_do_not_share_names);
        $callback!(what_points_at_an_entry_is_known);
        $callback!(accepted_values_read_back_the_same);
    };
}

/// Calls `$callback!(name)` for every case in [`access`].
#[macro_export]
macro_rules! for_each_access_case {
    ($callback:ident) => {
        $callback!(a_new_site_has_the_familiar_roles);
        $callback!(a_user_has_one_role_after_a_change);
        $callback!(the_last_administrator_stays);
        $callback!(nobody_gives_more_than_they_have);
        $callback!(a_new_content_type_takes_nothing_from_whoever_gives_a_role);
        $callback!(whoever_wrote_something_leaves_only_a_name);
        $callback!(two_users_do_not_share_an_address);
        $callback!(a_change_waits_for_nobody_who_lost_the_right);
    };
}

/// Calls `$callback!(name)` for every case in [`operations`].
#[macro_export]
macro_rules! for_each_operation_case {
    ($callback:ident) => {
        $callback!(edits_stay_in_the_draft_until_someone_publishes);
        $callback!(two_editors_keep_each_others_changes);
        $callback!(what_somebody_begins_and_goes_on_with_is_not_written_over);
        $callback!(publishing_needs_the_version_that_was_seen);
        $callback!(autosaves_become_one_version);
        $callback!(every_operation_asks_who_is_calling);
        $callback!(history_says_who_did_what_through_which_tool);
        $callback!(one_change_is_undone_and_the_rest_stays);
        $callback!(a_session_is_undone_whole_or_not_at_all);
        $callback!(any_series_of_changes_can_be_undone);
        $callback!(a_draft_follows_what_changes_elsewhere);
        $callback!(shared_values_need_rights_to_every_version);
        $callback!(a_content_type_is_made_with_its_fields);
        $callback!(a_content_type_takes_no_name_that_means_something);
        $callback!(what_happens_right_before_a_write_is_seen);
        $callback!(the_trash_keeps_an_entry_until_it_is_deleted_for_good);
        $callback!(lists_show_each_entry_once_and_only_what_may_be_read);
        $callback!(new_entries_are_checked);
        $callback!(lists_are_read_both_ways);
        $callback!(lists_miss_nothing_that_changes_while_they_are_read);
        $callback!(what_someone_writes_over_is_told_and_kept);
        $callback!(what_was_put_back_is_written_over_like_anything_else);
        $callback!(an_edit_is_only_so_far_behind);
        $callback!(visitors_only_see_what_is_published);
        $callback!(an_address_belongs_to_one_thing);
        $callback!(visitors_see_each_language_apart);
        $callback!(a_page_can_be_the_front_page);
        $callback!(a_draft_can_wait_to_be_the_front_page);
        $callback!(a_page_without_a_title_is_called_something);
        $callback!(a_menu_reads_no_content);
    };
}

/// Calls `$callback!(name)` for every case in [`addresses`].
#[macro_export]
macro_rules! for_each_address_case {
    ($callback:ident) => {
        $callback!(an_old_address_leads_to_the_new_one);
        $callback!(an_address_belongs_to_who_took_it);
        $callback!(what_is_under_a_page_moves_with_it);
        $callback!(an_old_address_stays_in_its_language);
        $callback!(what_is_published_is_listed);
    };
}

/// Calls `$callback!(name)` for every case in [`saves`].
#[macro_export]
macro_rules! for_each_save_case {
    ($callback:ident) => {
        $callback!(a_save_is_done_once);
        $callback!(what_somebody_has_not_seen_is_told_however_it_was_saved);
        $callback!(nobody_takes_away_what_they_have_not_seen);
        $callback!(two_people_write_in_one_text);
        $callback!(old_windows_are_forgotten);
        $callback!(the_saves_of_an_entry_go_with_it);
    };
}

/// Calls `$callback!(name)` for every case in [`library`].
#[macro_export]
macro_rules! for_each_library_case {
    ($callback:ident) => {
        $callback!(a_picture_is_uploaded_and_described);
        $callback!(people_do_with_pictures_what_their_role_may);
        $callback!(the_same_file_is_stored_once);
        $callback!(a_replaced_file_can_be_brought_back_for_30_days);
        $callback!(the_trash_keeps_a_picture_for_30_days);
        $callback!(a_deleted_picture_leaves_nothing_of_its_own);
        $callback!(a_picture_says_which_entries_use_it);
        $callback!(pictures_are_listed_and_searched);
        $callback!(the_library_knows_how_many_and_what_is_next);
        $callback!(the_trash_says_who_and_can_be_emptied);
        $callback!(changes_of_other_parts_of_a_picture_both_stay);
        $callback!(the_library_has_a_total_that_can_be_limited);
        $callback!(files_that_nobody_uses_are_found);
        $callback!(a_large_clean_up_ends);
        $callback!(the_uploader_of_a_picture_keeps_a_name);
    };
}

/// Calls `$callback!(name)` for every case in [`pictures`].
#[macro_export]
macro_rules! for_each_picture_case {
    ($callback:ident) => {
        $callback!(an_entry_says_which_pictures_it_uses);
        $callback!(whoever_puts_a_picture_in_may_use_pictures);
        $callback!(no_entry_points_at_a_picture_that_does_not_exist);
        $callback!(a_picture_can_go_while_its_page_is_saved);
        $callback!(two_people_describe_a_picture_on_a_page);
        $callback!(an_entry_has_a_main_picture);
    };
}

/// Calls `$callback!(name)` for every case in [`picture_tools`].
#[macro_export]
macro_rules! for_each_picture_tool_case {
    ($callback:ident) => {
        $callback!(an_ai_tool_does_with_pictures_what_it_was_given);
        $callback!(what_was_done_to_a_picture_can_be_undone);
        $callback!(a_tool_undoes_its_own_upload_without_the_right_to_throw_away);
        $callback!(an_ai_tool_takes_no_picture_from_visitors_without_the_right_to_publish);
    };
}

/// Calls `$callback!(name)` for every case in [`ai_tools`].
#[macro_export]
macro_rules! for_each_ai_tool_case {
    ($callback:ident) => {
        $callback!(a_tool_takes_back_its_own_draft_without_the_trash);
        $callback!(a_tool_takes_back_nothing_that_others_had_to_do_with);
        $callback!(a_search_finds_words_on_the_pages);
        $callback!(a_search_finds_only_what_may_be_read);
        $callback!(a_search_takes_few_queries);
        $callback!(what_visitors_see_is_read_beside_the_draft);
    };
}

/// Calls `$callback!(name)` for every case in [`marks`].
#[macro_export]
macro_rules! for_each_mark_case {
    ($callback:ident) => {
        $callback!(what_ai_tools_change_is_marked_until_someone_keeps_it);
        $callback!(what_came_and_went_is_marked_with_what_is_inside_it);
        $callback!(what_comes_back_is_compared_with_what_was_there);
        $callback!(an_entry_by_a_tool_is_marked_as_a_whole);
        $callback!(only_people_keep_and_only_what_they_saw);
        $callback!(two_people_keep_and_undo_at_the_same_moment);
        $callback!(marks_go_with_the_entry_and_nowhere_else);
        $callback!(news_is_for_those_who_may_know);
        $callback!(any_series_of_changes_has_the_right_marks);
        $callback!(a_long_history_takes_few_queries);
        $callback!(a_save_while_the_marks_are_read_is_in_them);
        $callback!(comparing_many_long_texts_takes_only_so_much_work);
    };
}

/// Calls `$callback!(name)` for every case in [`menus`].
#[macro_export]
macro_rules! for_each_menu_case {
    ($callback:ident) => {
        $callback!(a_menu_is_seen_when_it_is_published_and_placed);
        $callback!(a_menu_follows_its_pages);
        $callback!(a_menu_speaks_the_language_of_the_page);
        $callback!(several_people_change_a_menu);
        $callback!(two_people_choose_for_a_place_at_once);
        $callback!(a_menu_goes_to_the_trash_and_comes_back);
        $callback!(what_was_done_to_a_menu_can_be_undone);
        $callback!(menus_are_for_editors_and_their_tools);
        $callback!(a_long_menu_takes_few_queries);
        $callback!(a_long_menu_of_subpages_takes_few_queries);
        $callback!(the_last_change_is_read_without_the_rest);
        $callback!(only_who_may_publish_changes_what_visitors_see);
        $callback!(a_menu_is_placed_while_a_tool_throws_it_away);
        $callback!(something_is_put_in_its_place);
        $callback!(an_item_is_more_than_a_link);
        $callback!(an_item_is_for_who_was_chosen);
        $callback!(a_stored_address_is_checked_too);
        $callback!(an_address_has_an_end);
    };
}

/// Calls `$callback!(name)` for every case in [`rows`].
#[macro_export]
macro_rules! for_each_row_case {
    ($callback:ident) => {
        $callback!(rows_have_edits_of_their_own);
        $callback!(two_people_work_in_rows);
        $callback!(a_row_that_is_gone_is_told_and_comes_back);
        $callback!(changes_to_rows_are_undone);
        $callback!(what_ai_tools_do_in_rows_is_marked);
        $callback!(two_people_write_in_one_row);
        $callback!(rows_are_published_and_come_back);
    };
}

/// Calls `$callback!(name)` for every case in [`types`].
#[macro_export]
macro_rules! for_each_type_case {
    ($callback:ident) => {
        $callback!(a_type_is_made_piece_by_piece);
        $callback!(what_is_taken_away_is_told_and_comes_back);
        $callback!(changes_to_types_are_undone);
        $callback!(the_history_of_a_type_says_what_moved);
        $callback!(many_types_are_one_list);
        $callback!(choosing_among_types_is_one_question);
        $callback!(two_people_make_one_type);
        $callback!(posts_get_fields_too);
        $callback!(a_type_without_entries_is_deleted);
        $callback!(who_may_make_types);
        $callback!(what_a_field_can_point_at);
        $callback!(every_field_is_shown_to_visitors);
    };
}

/// Calls `$callback!(name)` for every case in [`templates`].
#[macro_export]
macro_rules! for_each_template_case {
    ($callback:ident) => {
        $callback!(a_header_is_around_every_page_when_it_is_published);
        $callback!(a_template_speaks_the_language_of_the_page);
        $callback!(templates_are_for_those_who_change_the_design);
        $callback!(a_template_is_nothing_by_itself);
        $callback!(a_list_has_only_what_visitors_can_see);
        $callback!(a_template_is_where_its_rules_say);
    };
}

/// Calls `$callback!(name)` for every case in [`design`].
#[macro_export]
macro_rules! for_each_design_case {
    ($callback:ident) => {
        $callback!(administrators_write_css);
        $callback!(the_site_has_css_of_its_own);
        $callback!(a_site_has_fonts_of_its_own);
    };
}

/// A clock and random source under the test's control. The same calls always give the same ids.
#[derive(Debug)]
pub struct World {
    now: AtomicI64,
    random: AtomicU64,
    hlc: Mutex<HlcClock>,
}

impl Default for World {
    fn default() -> Self {
        Self::new(1)
    }
}

impl Clock for World {
    fn now(&self) -> Timestamp {
        Timestamp::from_unix_millis(self.now.load(Ordering::Relaxed))
    }
}

impl Rng for World {
    /// SplitMix64: well spread, and different on every call.
    fn fill_bytes(&self, buffer: &mut [u8]) -> Result<()> {
        for chunk in buffer.chunks_mut(8) {
            let mut word = self.random.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
            word = (word ^ (word >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            word = (word ^ (word >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            chunk.copy_from_slice(&(word ^ (word >> 31)).to_le_bytes()[..chunk.len()]);
        }
        Ok(())
    }
}

impl World {
    /// A world for the device `node`. Worlds of different nodes make different ids.
    #[must_use]
    pub fn new(node: u64) -> Self {
        Self {
            now: AtomicI64::new(1_766_275_200_123),
            random: AtomicU64::new(node.wrapping_mul(0xD1B5_4A32_D192_ED03)),
            hlc: Mutex::new(HlcClock::new(NodeId(node))),
        }
    }

    /// Move the clock forward.
    pub fn pass(&self, millis: i64) {
        self.now.fetch_add(millis, Ordering::Relaxed);
    }

    /// A new id.
    #[must_use]
    pub fn id(&self) -> Id {
        Id::generate(self, self).expect("the test clock and random source never fail")
    }

    /// A draft of the post type `post` in English.
    #[must_use]
    pub fn post(&self, title: &str, slug: &str) -> Post {
        let english = "en".parse().expect("it's a language tag");
        Post::draft(self.id(), &english, "post", title, slug)
    }

    /// A new changeset, made by the system at `server`.
    #[must_use]
    pub fn builder(&self) -> ChangeSetBuilder<'_, Self, Self> {
        self.builder_for(Actor::system())
    }

    /// A new changeset, made by `actor` at `server`.
    #[must_use]
    pub fn builder_for(&self, actor: Actor) -> ChangeSetBuilder<'_, Self, Self> {
        let hlc = self.hlc.lock().expect("no test holds the clock").tick(self.now());
        let hlc = hlc.expect("the test clock ticks");
        ChangeSet::builder(self, self, hlc, actor, "server").expect("a changeset starts")
    }

    /// The changeset that `build` describes, made by the system at `server`. It writes field values as
    /// they are, without definitions, because most cases are about storage itself.
    pub fn changes(&self, build: impl FnOnce(&mut ChangeSetBuilder<'_, Self, Self>) -> Result<()>) -> ChangeSet {
        let mut builder = self.builder().without_field_checks();
        build(&mut builder).expect("the test's changeset is valid");
        builder.build()
    }

    /// Insert `record`, and return it as stored.
    pub async fn insert<S: Storage>(&self, storage: &S, record: Record) -> Record {
        let (kind, id) = (record.kind, record.id);
        let changes = self.changes(|builder| builder.insert(record).map(|_| ()));
        apply(storage, &changes).await;
        stored(storage, kind, id).await
    }
}

impl Host for World {
    fn tick(&self, after: Option<Hlc>) -> Result<Hlc> {
        let mut clock = self.hlc.lock().expect("no test holds the clock");
        match after {
            Some(after) => clock.observe(after, self.now()),
            None => clock.tick(self.now()),
        }
    }

    fn origin(&self) -> &'static str {
        "server"
    }
}

/// A page with one paragraph, as stored.
#[must_use]
pub fn page_saying(text: &str) -> Json {
    let page = json!({ "format": 1, "root": [
        { "id": "paragraph1", "type": "core/paragraph", "version": 1, "props": { "text": text } },
    ] });
    Page::from_json(&page, &Elements::built_in())
        .expect("it's a page")
        .to_json()
}

/// Apply `changes`, which must succeed.
pub async fn apply<S: Storage>(storage: &S, changes: &ChangeSet) -> Applied {
    storage.apply(changes).await.expect("the changeset applies")
}

/// The stored record, which must exist.
pub async fn stored<S: Storage>(storage: &S, kind: Kind, id: Id) -> Record {
    storage
        .load(kind, id)
        .await
        .expect("the record loads")
        .expect("the record exists")
}
