fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(feature = "embedded")]
    embed();
}

#[cfg(feature = "embedded")]
fn embed() {
    use sha2::{Digest, Sha256};
    use std::{env, fs, path::PathBuf};
    println!("cargo:rerun-if-env-changed=ONEPASSWORD_CORE_PATH");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("core.wasm");
    let Some(path) = env::var_os("ONEPASSWORD_CORE_PATH") else {
        fs::write(out, []).unwrap();
        return;
    };
    let path = PathBuf::from(path);
    println!("cargo:rerun-if-changed={}", path.display());
    let bytes = fs::read(path).expect("cannot read ONEPASSWORD_CORE_PATH");
    assert_eq!(bytes.len(), 13_410_917, "unexpected 1Password core size");
    assert_eq!(
        Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>(),
        "63e47f361fd31c35fd702db07d957e8b43ab3efd9fd0d84b9b6afbc2c16cfc87",
        "unexpected 1Password core checksum"
    );
    fs::write(out, bytes).unwrap();
}
