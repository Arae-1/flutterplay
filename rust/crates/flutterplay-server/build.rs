// SPDX-License-Identifier: GPL-3.0-or-later
//! Build script that embeds static WebUI assets from `../../../remote`.

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

fn mime_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js" | "mjs") => "application/javascript; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    println!("cargo:rerun-if-changed={}", dir.display());
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_files(root, &path, out);
        } else if path.is_file() {
            println!("cargo:rerun-if-changed={}", path.display());
            if let Ok(rel) = path.strip_prefix(root) {
                let rel_str = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                if let Ok(abs) = fs::canonicalize(&path) {
                    out.push((rel_str, abs));
                }
            }
        }
    }
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let remote_dir = manifest_dir.join("../../../remote");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let dest = out_dir.join("webui_assets.rs");

    let mut files = Vec::new();
    if remote_dir.exists() {
        collect_files(&remote_dir, &remote_dir, &mut files);
    } else {
        println!("cargo:rerun-if-changed={}", remote_dir.display());
    }

    let mut out = fs::File::create(&dest).expect("create webui_assets.rs");
    writeln!(
        out,
        "/// Look up an embedded WebUI asset by normalized request path."
    )
    .unwrap();
    writeln!(
        out,
        "pub fn lookup(path: &str) -> Option<(&'static str, &'static [u8])> {{"
    )
    .unwrap();
    writeln!(out, "    let rel = path.trim_start_matches('/');").unwrap();
    writeln!(
        out,
        "    let rel = if rel.is_empty() {{ \"index.html\" }} else {{ rel }};"
    )
    .unwrap();
    writeln!(out, "    match rel {{").unwrap();
    for (rel, abs) in &files {
        let mime = mime_type_for(abs);
        writeln!(
            out,
            "        {rel:?} => Some(({mime:?}, include_bytes!({:?}))),",
            abs.to_string_lossy()
        )
        .unwrap();
    }
    writeln!(out, "        _ => None,").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "}}").unwrap();
}
