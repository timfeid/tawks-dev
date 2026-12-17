use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=src/Counter.forma");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let src = PathBuf::from("src/Counter.forma");
    let dst = out_dir.join("counter.rs");

    if let Err(err) = forma_compiler::compile_file("Counter", &src, &dst) {
        eprintln!("\n{err}");
        panic!("forma compilation failed");
    }
}
