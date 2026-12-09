fn main() {
    // 图标与版本资源：编译 assets/app.rc（存在时才编译）。
    let rc = std::path::Path::new("assets/app.rc");
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if rc.exists() {
        let result = embed_resource::compile("assets/app.rc", embed_resource::NONE);
        println!("cargo:warning=embed-resource result: {result:?}");
    } else {
        println!("cargo:warning=assets/app.rc not found at {:?}", std::env::current_dir());
    }
    // Win8+ API 导入在编译后通过二进制补丁消除（build.rs 不链接 .o）
}
