//! The migrations, in the order they run. `docs/migrations.md` explains how to write one.

componentor_migrations::sequence! {
    /// The control plane's tables, under the release that brings each change.
    pub static CONTROL_PLANE = "control-plane" {
        "0.1.0" => [
            "2026_12_22_100000_create_sessions_table.rs",
            "2026_12_22_110000_create_people_table.rs",
            "2026_12_22_110100_create_identities_table.rs",
            "2026_12_22_110200_create_accounts_table.rs",
            "2026_12_22_110300_create_memberships_table.rs",
            "2026_12_22_110400_create_audit_log_table.rs",
            "2026_12_22_110500_create_rate_limits_table.rs",
            "2026_12_22_120000_create_passkeys_table.rs",
            "2026_12_22_120100_create_second_steps_table.rs",
            "2026_12_22_120200_create_recovery_codes_table.rs",
            "2026_12_22_130000_add_session_round_to_people.rs",
            "2026_12_22_140000_add_protected_since_to_people.rs",
            "2026_12_22_150000_create_accepted_terms_table.rs",
            "2026_12_22_160000_add_delete_at_to_people.rs",
            "2026_12_23_100000_create_staff_table.rs",
            "2026_12_23_100100_create_bans_table.rs",
            "2026_12_23_100200_create_blocked_logins_table.rs",
            "2026_12_23_110000_create_site_names_table.rs",
            "2026_12_23_120000_create_name_reviews_tables.rs",
            "2026_12_23_120100_create_name_cases_tables.rs",
            "2026_12_23_120200_create_name_complaints_table.rs",
            "2026_12_23_130000_create_notices_tables.rs",
            "2026_12_23_140000_create_deleted_accounts_table.rs",
            "2026_12_23_150000_create_email_tables.rs",
            "2026_12_23_160000_add_unused_accounts.rs",
            "2026_12_23_170000_add_appealed_in_to_site_names.rs",
            "2026_12_23_180000_create_invitations_table.rs",
            "2026_12_23_180100_create_organization_decisions_tables.rs",
            "2026_12_23_190000_create_owner_searches_tables.rs",
            "2026_12_23_200000_create_installations_tables.rs",
            "2026_12_25_100000_create_hosted_sites_tables.rs",
            "2026_12_28_100000_create_apple_tables.rs",
            "2026_12_31_100000_add_what_staff_see_to_hosted_sites.rs",
        ],
    }
}
