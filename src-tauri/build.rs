fn main() {
    let dist = std::path::Path::new("../dist");
    if !dist.join("index.html").exists() {
        std::fs::create_dir_all(dist).expect("create dist");
        std::fs::write(dist.join("index.html"), "<!doctype html><html><body></body></html>").expect("write dist");
    }
    tauri_build::build()
}
