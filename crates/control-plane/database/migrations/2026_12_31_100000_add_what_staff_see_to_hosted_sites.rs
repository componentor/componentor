//! What the program that runs sites says about each, for staff (record 0011).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    // The end of the name of its image, such as `0.8.0`.
    step.add_column("hosted_sites", "version", |table| {
        table.string("version").length(64).nullable();
    });
    // When it was last copied for another place, and how many bytes that took.
    step.add_column("hosted_sites", "copied_at", |table| {
        table.timestamp("copied_at").nullable();
    });
    step.add_column("hosted_sites", "copy_bytes", |table| {
        table.big_integer("copy_bytes").nullable();
    });
}
