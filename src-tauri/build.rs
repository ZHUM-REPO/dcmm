fn main() {
    // DCMM's versions have a fourth number, which Cargo and Tauri only know as
    // what stands behind a plus sign: 1.0.0+30 is 1.0.0.30.
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default().replace('+', ".");
    println!("cargo:rustc-env=DCMM_VERSION={version}");
    tauri_build::build()
}
