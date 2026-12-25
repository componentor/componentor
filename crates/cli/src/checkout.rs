//! Finding the Componentor source code to work on.

use std::env;
use std::path::{Path, PathBuf};

use crate::Result;

/// The root of the checkout that the current directory is in.
pub(crate) fn current() -> Result<PathBuf> {
    let directory = env::current_dir()?;
    find(&directory).ok_or_else(|| {
        format!(
            "{} isn't inside a copy of Componentor's source code. \
             Go to the folder you cloned it into, and try again.",
            directory.display()
        )
        .into()
    })
}

/// The nearest checkout that `directory` is in, which may be a worktree inside another checkout.
fn find(directory: &Path) -> Option<PathBuf> {
    directory
        .ancestors()
        .find(|root| root.join("Cargo.toml").is_file() && root.join("crates/server/Cargo.toml").is_file())
        .map(Path::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_checkout_is_found_from_anywhere_inside_it() {
        let package = Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = package.ancestors().nth(2).unwrap();
        for directory in [root, package, &package.join("src")] {
            assert_eq!(find(directory).as_deref(), Some(root));
        }
    }

    #[test]
    fn there_is_no_checkout_outside_one() {
        assert_eq!(find(&env::temp_dir()), None);
    }
}
