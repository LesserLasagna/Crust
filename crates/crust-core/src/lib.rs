//! Core headless pixel-painting engine for Crust.

/// Returns the crate name for smoke verification during bootstrap.
#[must_use]
pub const fn crate_name() -> &'static str {
    "crust-core"
}

#[cfg(test)]
mod tests {
    use super::crate_name;

    #[test]
    fn smoke_crate_name() {
        assert_eq!(crate_name(), "crust-core");
    }
}
