//! Tells the tests where `tools/build_ocr.sh` has put the library. What ships has it beside the program.

fn main() {
    let target = std::env::var("TARGET").expect("cargo says for what this is built");
    let variable = format!("OCR_DIR_{}", target.to_uppercase().replace('-', "_"));
    println!("cargo:rerun-if-env-changed={variable}");
    let Ok(place) = std::env::var(&variable) else {
        panic!("{variable} is not set. First run: eval \"$(bash tools/build_ocr.sh)\"");
    };
    println!("cargo:rustc-env=IM_OCR_DIR={place}");
}
