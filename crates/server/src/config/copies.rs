use laravel::config::Section;

/// Whether somebody makes copies of a database that the server can't copy itself (record 0010, decision 15).
#[derive(Debug, Section)]
pub struct Copies {
    /// Says so before every upgrade, for a server where nobody can answer the question.
    #[env("DATABASE_COPY_EXISTS", default = false)]
    pub exist: bool,
}
