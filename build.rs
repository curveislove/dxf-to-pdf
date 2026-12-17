fn main() {
    let root = std::path::Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let rc = std::fs::read_dir(root)
        .unwrap()
        .flatten()
        .map(|d| d.path().join("x64/rc.exe"))
        .filter(|p| p.exists())
        .max()
        .unwrap();
    let res = format!("{}/app.res", std::env::var("OUT_DIR").unwrap());
    assert!(std::process::Command::new(rc)
        .args(["/nologo", "/fo", &res, "app.rc"])
        .status()
        .unwrap()
        .success());
    println!("cargo:rustc-link-arg={res}");
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=Layers.ico");
}
