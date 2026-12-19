//! Rebuild `crust-core` whenever `CRUST_RELEASE_TAG` changes in the environment.

fn main() {
    println!("cargo:rerun-if-env-changed=CRUST_RELEASE_TAG");
}
