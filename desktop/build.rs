use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=assets/airscope.ico");
    println!("cargo:rerun-if-changed=../assets/aircraft");
    embed_photos();

    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/airscope.ico");
    resource.set("ProductName", "AirScope");
    resource.set("FileDescription", "AirScope");
    resource.set("LegalCopyright", "MIT License");
    resource.compile().expect("could not embed the Windows icon and version details");
}

/// Builds the lookup for the manufacturer-livery photos shared with the website.
fn embed_photos() {
    let folder = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../assets/aircraft").canonicalize().unwrap();
    let mut arms = String::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|extension| extension == "webp") {
            arms += &format!("        {:?} => include_bytes!({:?}),\n", path.file_stem().unwrap().to_str().unwrap(), path.to_str().unwrap());
        }
    }
    let code = format!("pub fn photo(slug: &str) -> Option<&'static [u8]> {{\n    Some(match slug {{\n{arms}        _ => return None,\n    }})\n}}\n");
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("livery.rs"), code).unwrap();
}
