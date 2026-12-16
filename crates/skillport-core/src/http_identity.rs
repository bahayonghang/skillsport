//! Compile-time HTTP identity shared by commands and services.
//!
//! This module is intentionally free of Tauri, command, database, and service
//! dependencies so both layers send the same `skillport/<version>` user-agent.

pub const APP_USER_AGENT: &str = concat!("skillport/", env!("CARGO_PKG_VERSION"));

#[cfg(test)]
mod tests {
    use super::APP_USER_AGENT;

    #[test]
    fn user_agent_keeps_the_product_name_after_the_crate_split() {
        // The identity is the product, not the crate that compiles it: GitHub
        // and skills.sh have always seen `skillport/<version>`.
        assert_eq!(
            APP_USER_AGENT.split_once('/'),
            Some(("skillport", env!("CARGO_PKG_VERSION")))
        );
    }
}
