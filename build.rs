use std::path::{Path, PathBuf};

fn main() {
    let target = std::env::var("TARGET").unwrap_or_default();
    let libraw_root = PathBuf::from("lib/LibRaw");
    let src_root = libraw_root.join("src");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=lib/LibRaw/libraw/libraw.h");
    println!("cargo:rerun-if-changed=lib/LibRaw/libraw/libraw_types.h");

    let mut cpp_files = Vec::new();
    collect_cpp_files(&src_root, &mut cpp_files);

    let mut build = cc::Build::new();
    build.cpp(true);
    build.std("c++17");
    build.include(&libraw_root);
    build.define("LIBRAW_NODLL", None);
    build.warnings(false);

    // Enable OpenMP on all platforms except macOS (Apple Clang does not support -fopenmp).
    if !target.contains("apple") {
        build.flag("-fopenmp");
        println!("cargo:rustc-link-lib=gomp");
    }

    // When cross-compiling for Windows GNU, force MinGW toolchain binaries.
    if target.contains("windows-gnu") {
        build.compiler("x86_64-w64-mingw32-g++");
        build.define("_USE_MATH_DEFINES", None);
        // Statically link C++ standard library to avoid libstdc++-6.dll dependency
        build.flag("-static-libstdc++");
    }

    for file in cpp_files {
        build.file(file);
    }

    build.compile("raw");

    // Ensure all targets (including `cargo test` harnesses) link the generated static lib.
    println!("cargo:rustc-link-lib=static=raw");
    println!(
        "cargo:rustc-link-search=native={}",
        std::env::var("OUT_DIR").expect("OUT_DIR is not set")
    );

    // For Windows GNU target, ensure C++ standard library is statically linked
    if target.contains("windows-gnu") {
        println!("cargo:rustc-link-arg=-static-libgcc");
        println!("cargo:rustc-link-arg=-static-libstdc++");
    }

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR is not set"));
    // Find GCC include path for `include_next` resolution (needed on Debian/Ubuntu)
    let gcc_include = if target.contains("windows-gnu") {
        find_gcc_include_dir("x86_64-w64-mingw32-gcc")
    } else {
        find_gcc_include_dir("gcc")
    };

    let mut builder = bindgen::Builder::default()
        .header("lib/LibRaw/libraw/libraw.h")
        .clang_arg(format!("--target={target}"))
        .clang_arg("-Ilib/LibRaw")
        .allowlist_function("libraw_.*")
        .allowlist_type("libraw_.*")
        .allowlist_var("LIBRAW_.*");

    if let Some(path) = gcc_include {
        builder = builder.clang_arg(format!("-I{}", path));
    }

    let bindings = builder
        .generate()
        .expect("Unable to generate bindings");

    bindings
        .write_to_file(out_dir.join("bindings.rs"))
        .expect("Couldn't write bindings");
}

fn collect_cpp_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir).expect("failed to read source directory");
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let rel = path.to_string_lossy();
            if rel.contains("/integration") {
                continue;
            }
            collect_cpp_files(&path, out);
        } else if matches!(path.extension().and_then(|e| e.to_str()), Some("cpp" | "c")) {
            // Skip placeholder files (_ph.cpp) which duplicate symbols from real implementations
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.ends_with("_ph.cpp") {
                continue;
            }
            out.push(path);
        }
    }
}

/// Find the GCC private include directory (provides `limits.h` for `#include_next`).
fn find_gcc_include_dir(gcc_bin: &str) -> Option<String> {
    // Try `<gcc> -print-file-name=include` to find the private include path.
    let output = std::process::Command::new(gcc_bin)
        .arg("-print-file-name=include")
        .output()
        .ok()?;
    if output.status.success() {
        let path = String::from_utf8(output.stdout).ok()?;
        let path = path.trim().to_string();
        if !path.is_empty() && path != "include" {
            return Some(path);
        }
    }
    None
}
