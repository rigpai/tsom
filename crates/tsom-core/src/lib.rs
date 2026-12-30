//! The tsom engine.
//!
//! The `tsom` command and the desktop app both call this crate.
//! Nothing is built yet. The engine can only report its version.
//! `docs/rfcs/0001-a-manuscript-cites-the-corpus-by-span.md` holds the design.

/// Returns the engine's version.
#[must_use]
pub const fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::version;

    #[test]
    fn version_has_three_numbers() {
        let parts: Vec<&str> = version().split('.').collect();
        assert_eq!(parts.len(), 3, "not a three-part version: {}", version());
        for part in parts {
            assert!(part.parse::<u64>().is_ok(), "not a number: {part}");
        }
    }
}
