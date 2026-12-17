use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());

    let build_sha = Command::new("git")
        .args(["rev-parse", "--short=7", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "dev".into());
    println!("cargo:rustc-env=FORMA_BUILD_SHA={build_sha}");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        // Preserve Objective-C categories in libwebrtc.a (e.g. NSString+StdString
        // used by +[RTCVideoEncoderVP9 scalabilityModes]) so joining a LiveKit
        // voice lobby never throws NSInvalidArgumentException on macOS.
        println!("cargo:rustc-link-arg=-ObjC");

        // Compile & link our VideoToolbox H.264 decoder bridge + embedded WKWebView activity host + macOS Dock icon / tawks:// URL handler + VoiceProcessingIO hardware AEC.
        let fix_src = manifest_dir.join("macos_h264_fix.m");
        let wv_src = manifest_dir.join("macos_webview.m");
        let app_src = manifest_dir.join("macos_app_hooks.m");
        let aec_src = manifest_dir.join("macos_voice_aec.m");
        println!("cargo:rerun-if-changed={}", fix_src.display());
        println!("cargo:rerun-if-changed={}", wv_src.display());
        println!("cargo:rerun-if-changed={}", app_src.display());
        println!("cargo:rerun-if-changed={}", aec_src.display());
        let obj_h264 = out_dir.join("macos_h264_fix.o");
        let obj_wv = out_dir.join("macos_webview.o");
        let obj_app = out_dir.join("macos_app_hooks.o");
        let obj_aec = out_dir.join("macos_voice_aec.o");
        let lib = out_dir.join("libforma_macos_h264_fix.a");
        for (src, obj, label) in [
            (&fix_src, &obj_h264, "macos_h264_fix.m"),
            (&wv_src, &obj_wv, "macos_webview.m"),
            (&app_src, &obj_app, "macos_app_hooks.m"),
            (&aec_src, &obj_aec, "macos_voice_aec.m"),
        ] {
            let cc_status = Command::new("clang")
                .args(["-c", "-fobjc-arc", "-O2", "-o"])
                .arg(obj)
                .arg(src)
                .status()
                .unwrap_or_else(|e| panic!("failed to invoke clang for {label}: {e}"));
            assert!(cc_status.success(), "clang failed on {label}");
        }
        let ar_status = Command::new("ar")
            .args(["rcs"])
            .arg(&lib)
            .arg(&obj_h264)
            .arg(&obj_wv)
            .arg(&obj_app)
            .arg(&obj_aec)
            .status()
            .expect("failed to invoke ar for libforma_macos_h264_fix.a");
        assert!(ar_status.success(), "ar failed on libforma_macos_h264_fix.a");
        println!("cargo:rustc-link-search=native={}", out_dir.display());
        println!("cargo:rustc-link-lib=static=forma_macos_h264_fix");
        println!("cargo:rustc-link-lib=framework=Foundation");
        println!("cargo:rustc-link-lib=framework=AppKit");
        println!("cargo:rustc-link-lib=framework=WebKit");
        println!("cargo:rustc-link-lib=framework=Carbon");
        println!("cargo:rustc-link-lib=framework=AudioToolbox");
        println!("cargo:rustc-link-lib=framework=CoreAudio");
        println!("cargo:rustc-link-lib=framework=AVFoundation");
    }

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Embed Windows application icon (`icon.ico`) into `forma-tawks-preview.exe` PE resources
        // so Explorer, Taskbar, Alt-Tab, and shortcuts display the native Tawks icon.
        let ico_src = manifest_dir.join("assets").join("icons").join("icon.ico");
        println!("cargo:rerun-if-changed={}", ico_src.display());
        if ico_src.exists() {
            let rc_path = out_dir.join("tawks_icon.rc");
            let res_path = out_dir.join("tawks_icon.res");
            let ico_escaped = ico_src.to_string_lossy().replace('\\', "\\\\");
            std::fs::write(&rc_path, format!("1 ICON \"{ico_escaped}\"\r\n"))
                .expect("write tawks_icon.rc");

            let rc_bin = find_windows_rc();
            if let Some(rc) = rc_bin {
                let status = Command::new(&rc)
                    .arg("/nologo")
                    .arg("/fo")
                    .arg(&res_path)
                    .arg(&rc_path)
                    .status();
                match status {
                    Ok(st) if st.success() && res_path.exists() => {
                        println!("cargo:rustc-link-arg={}", res_path.display());
                    }
                    other => {
                        println!(
                            "cargo:warning=rc.exe ({}) failed to embed icon.ico: {:?}",
                            rc.display(),
                            other
                        );
                    }
                }
            } else {
                println!("cargo:warning=Windows rc.exe not found; skipping PE icon.ico embed");
            }
        }
    }

    // Compile all `.forma` components in `src/` (including native `UnreadMarker` and `TypingIndicator`)
    let src_dir = PathBuf::from("src");
    if let Err(err) = forma_compiler::compile_dir(&src_dir, &out_dir) {
        eprintln!("\n{err}");
        panic!("forma compilation failed");
    }
}

fn find_windows_rc() -> Option<PathBuf> {
    for candidate in ["rc.exe", "llvm-rc.exe"] {
        if Command::new(candidate)
            .arg("/?")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok()
        {
            return Some(PathBuf::from(candidate));
        }
    }
    let kits_bin = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = std::fs::read_dir(&kits_bin) {
        let mut versions: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        for dir in versions.into_iter().rev() {
            for arch in ["x64", "x86", "arm64"] {
                let rc = dir.join(arch).join("rc.exe");
                if rc.exists() {
                    return Some(rc);
                }
            }
        }
    }
    None
}
