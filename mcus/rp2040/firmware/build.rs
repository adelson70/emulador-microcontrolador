//! Põe o memory.x onde o linker do cortex-m-rt procura.
use std::{env, fs, path::PathBuf};

fn main() {
    let saida = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(saida.join("memory.x"), include_bytes!("memory.x")).unwrap();
    println!("cargo:rustc-link-search={}", saida.display());
    println!("cargo:rerun-if-changed=memory.x");
}
