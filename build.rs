fn main() {
    if std::env::var("TARGET").unwrap().ends_with("windows-msvc") {
        println!("cargo:rustc-link-arg-bin=opticharge=/MANIFEST:EMBED");
        println!("cargo:rerun-if-changed=windows/app.manifest");
        println!("cargo:rustc-link-arg-bin=opticharge=/MANIFESTINPUT:windows/app.manifest");
    }
}
