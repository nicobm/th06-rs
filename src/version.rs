//! Build/version identity printed by `th06 --version`.

/// Cargo package version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Short git commit embedded at build time, with `-dirty` when tracked files
/// were modified, or `unknown` when built outside a git checkout.
pub const GIT_COMMIT: &str = env!("TH06_GIT_COMMIT");

/// Single-line terminal version label.
#[must_use]
pub fn label() -> String {
    format!("th06 {VERSION} (commit {GIT_COMMIT})")
}

#[cfg(test)]
mod tests {
    use super::*;

    const VERSION_FILE: &str = include_str!("../VERSION");

    #[test]
    fn version_label_contains_package_and_build_identity() {
        let text = label();
        assert_eq!(text, format!("th06 {VERSION} (commit {GIT_COMMIT})"));
        assert!(text.starts_with("th06 "));
        assert!(text.contains(" (commit "));
        assert!(text.ends_with(')'));
    }

    #[test]
    fn version_file_matches_package_version() {
        assert_eq!(VERSION_FILE.trim(), VERSION);
    }
}
