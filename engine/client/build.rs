use std::{env, path::PathBuf};

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest path"));
    let assets = manifest
        .ancestors()
        .nth(3)
        .expect("engine checkout must sit beside MC_Pixel_Studio")
        .join("MC_Pixel_Studio/assets")
        .canonicalize()
        .expect("shared MC_Pixel_Studio/assets is required");
    println!("cargo:rustc-env=MC_PIXEL_ASSETS={}", assets.display());
    println!("cargo:rerun-if-changed=build.rs");
}
