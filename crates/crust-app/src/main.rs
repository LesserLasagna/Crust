//! Desktop GUI entry point for Crust.

fn app_title() -> String {
    format!("Crust ({})", crust_core::crate_name())
}

fn main() {
    let _title = app_title();
}

#[cfg(test)]
mod tests {
    use super::{app_title, main};

    #[test]
    fn smoke_app_title() {
        main();
        assert_eq!(app_title(), "Crust (crust-core)");
    }
}
