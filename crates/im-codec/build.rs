//! Compiles the thin layer of C over FFmpeg and links the libraries that `tools/build_ffmpeg.sh` made.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const LIBRARIES: [&str; 6] = [
    "avdevice",
    "avformat",
    "avcodec",
    "swresample",
    "swscale",
    "avutil",
];

const SOURCES: [&str; 8] = [
    "src/source.c",
    "src/sound.c",
    "src/voice.c",
    "src/film.c",
    "src/sight.c",
    "src/coder.c",
    "src/tape.c",
    "src/camera.c",
];

fn main() {
    let target = env::var("TARGET").expect("set by cargo");
    let variable = format!("FFMPEG_DIR_{}", target.to_uppercase().replace('-', "_"));
    println!("cargo:rerun-if-changed=src/source.h");
    println!("cargo:rerun-if-changed=openh264");
    println!("cargo:rerun-if-env-changed={variable}");
    for source in SOURCES {
        println!("cargo:rerun-if-changed={source}");
    }
    let Some(ffmpeg) = env::var_os(&variable).map(PathBuf::from) else {
        panic!("{variable} is not set. First run: eval \"$(bash tools/build_ffmpeg.sh)\"");
    };
    let variable = format!("VOICE_DIR_{}", target.to_uppercase().replace('-', "_"));
    println!("cargo:rerun-if-env-changed={variable}");
    let Ok(voice) = env::var(&variable) else {
        panic!("{variable} is not set. First run: eval \"$(bash tools/build_voice.sh)\"");
    };
    // Only programs for testing look there. Others have the libraries in folders beside them.
    println!("cargo:rustc-env=IM_VOICE_DIR={voice}");
    let headers = ffmpeg.join("include");
    let mut layer = cc::Build::new();
    if target.ends_with("msvc") {
        // Its compiler also warns about headers that are not ours, unless told so.
        layer
            .flag(format!("/external:I{}", headers.display()))
            .flag("/external:W0");
    } else {
        layer.include(headers);
    }
    layer
        .files(SOURCES)
        .warnings_into_errors(cfg!(debug_assertions))
        .compile("im_codec_layer");

    // Programs that cargo runs only look for libraries below its own folder.
    let here = PathBuf::from(env::var_os("OUT_DIR").expect("set by cargo")).join("ffmpeg");
    fs::create_dir_all(&here).expect("a folder of our own");
    for folder in [ffmpeg.join("lib"), ffmpeg.join("bin")] {
        copy_libraries(&folder, &here);
    }
    println!("cargo:rustc-link-search=native={}", here.display());
    for library in LIBRARIES {
        println!("cargo:rustc-link-lib=dylib={library}");
    }
}

fn copy_libraries(from: &Path, to: &Path) {
    for entry in fs::read_dir(from).into_iter().flatten().flatten() {
        let (path, name) = (entry.path(), entry.file_name());
        let kind = [".so", ".dylib", ".dll", ".lib"];
        if path.is_file() && kind.iter().any(|end| name.to_string_lossy().contains(end)) {
            let _ = fs::copy(&path, to.join(name));
        }
    }
}
