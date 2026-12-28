//! Compile `apm.cpp` avec les options de `webrtc-sys`, contre la même libwebrtc.
use std::env;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=src/apm.cpp");
    let webrtc = webrtc_sys_build::webrtc_dir();
    if !webrtc.exists() {
        webrtc_sys_build::download_webrtc()?;
    }
    let entetes = webrtc.join("include");
    let mut compilation = cc::Build::new();
    compilation
        .cpp(true)
        .file("src/apm.cpp")
        .include(&entetes)
        .include(entetes.join("third_party/abseil-cpp"))
        .warnings(false);
    for (nom, valeur) in webrtc_sys_build::webrtc_defines() {
        compilation.define(&nom, valeur.as_deref());
    }
    let systeme = env::var("CARGO_CFG_TARGET_OS")?;
    if systeme == "windows" {
        compilation.flag("/std:c++20").flag("/EHsc");
    } else if systeme == "macos" {
        // Ici, libwebrtc.a utilise la libc++ du système.
        compilation.std("c++20").flag("-stdlib=libc++");
    } else {
        // libwebrtc.a contient sa propre libc++ : celle du système serait incompatible.
        if env::var_os("CXX").is_none() {
            compilation.compiler("clang++");
        }
        compilation
            .std("c++20")
            .flag("-nostdinc++")
            .flag(format!("-isystem{}", entetes.join("third_party/libc++/src/include").display()))
            .flag(format!(
                "-isystem{}",
                entetes.join("third_party/libc++abi/src/include").display()
            ))
            .include(entetes.join("buildtools/third_party/libc++"))
            .cpp_link_stdlib(None);
    }
    compilation.compile("ondcord_apm");
    Ok(())
}
