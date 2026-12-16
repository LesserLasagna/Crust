//! Short-lived rollout controls. Consent is always a separate requirement.

/// Features with an explicit cleanup deadline.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    /// Content-free product analytics.
    Analytics,
}

/// Metadata used by operators and the dead-flag check.
pub struct FlagSpec {
    /// Controlled feature.
    pub flag: Flag,
    /// Percentage environment variable.
    pub variable: &'static str,
    /// Deadline to remove or review the rollout.
    pub expires: &'static str,
    /// GitHub handle of the person who decides the rollout percentage.
    pub owner: &'static str,
    /// Next date the owner reviews the percentage, on or before `expires`.
    pub review: &'static str,
}

/// Active rollout registry.
pub const SPECS: [FlagSpec; 1] = [FlagSpec {
    flag: Flag::Analytics,
    variable: "CRUST_ANALYTICS_PERCENT",
    expires: "2027-06-30",
    owner: "@LesserLasagna",
    review: "2027-03-31",
}];

/// Tests whether this ephemeral session belongs to a rollout cohort.
#[must_use]
pub fn enabled(
    flag: Flag,
    session: uuid::Uuid,
    mut lookup: impl FnMut(&str) -> Option<String>,
) -> bool {
    SPECS
        .iter()
        .find(|spec| spec.flag == flag)
        .is_some_and(|spec| {
            let percent = lookup(spec.variable)
                .and_then(|value| value.parse::<u8>().ok())
                .unwrap_or(0)
                .min(100);
            session.as_u128() % 100 < u128::from(percent)
        })
}
