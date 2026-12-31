use std::{env, fs, path::PathBuf};

const LIBRARY: &str = "libmpv-2.dll";
const ICON: &str = "assets/favicon.ico";

fn main() {
    winresource::WindowsResource::new()
        .set_icon(ICON)
        .set("ProductName", "Mosgi Replay")
        .set("FileDescription", "Mosgi Replay")
        .compile()
        .expect("the program icon can be added");
    let source = PathBuf::from("libs").join(LIBRARY);
    println!("cargo::rerun-if-changed={ICON}");
    println!("cargo::rerun-if-changed={}", source.display());
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let beside_program = output
        .ancestors()
        .find(|folder| folder.ends_with("build"))
        .and_then(|folder| folder.parent())
        .unwrap()
        .join(LIBRARY);
    if source.exists() {
        fs::copy(source, beside_program).expect("libmpv-2.dll can be copied beside the program");
    } else {
        println!("cargo::warning=libs/{LIBRARY} is missing, so recordings can't be played");
    }
}
