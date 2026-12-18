fn main() {
    let candidates = [
        "android/LumierAndroidHelper.java",
        "src/android/LumierAndroidHelper.java",
        "LumierAndroidHelper.java",
        "../android/LumierAndroidHelper.java",
    ];
    let java_file = candidates
        .iter()
        .copied()
        .find(|p| std::path::Path::new(p).exists())
        .expect("LumierAndroidHelper.java not found in client/android/ or client/");
    println!("cargo:rerun-if-changed={}", java_file);
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("android") {
        return;
    }

    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let classes_dir = out_dir.join("java_classes");
    let _ = std::fs::create_dir_all(&classes_dir);

    let android_jar = android_build::android_jar(None).expect("android.jar not found");
    android_build::JavaBuild::new()
        .class_path(android_jar)
        .classes_out_dir(classes_dir.clone())
        .file(java_file)
        .compile()
        .expect("javac failed");

    let pkg_dir = classes_dir.join("com").join("lumier");
    assert!(
        pkg_dir.join("LumierAndroidHelper.class").exists(),
        "javac did not produce LumierAndroidHelper.class"
    );

    let d8_jar = android_build::android_d8_jar(None).expect("d8.jar not found");
    let java = android_build::java().expect("java not found");

    let mut cmd = std::process::Command::new(java);
    cmd.arg("-cp")
        .arg(&d8_jar)
        .arg("com.android.tools.r8.D8")
        .arg("--min-api")
        .arg("26")
        .arg("--output")
        .arg(&out_dir);

    for entry in std::fs::read_dir(&pkg_dir).unwrap().flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("class") {
            cmd.arg(path);
        }
    }

    let status = cmd.status().expect("failed to execute d8");
    assert!(status.success(), "d8 failed");
}
