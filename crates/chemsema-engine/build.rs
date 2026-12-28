use flate2::{write::GzEncoder, Compression};
use std::{env, fs, io::Write, path::PathBuf};

use serde::Deserialize;
use serde_json::{json, value::RawValue};
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Manifest {
    version: u32,
    aliases: BTreeMap<String, String>,
    families: BTreeMap<String, Family>,
}

#[derive(Deserialize)]
struct Family {
    faces: BTreeMap<String, Box<RawValue>>,
}

fn main() {
    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let source = manifest_dir.join("../../shared/glyph_outlines.json");
    println!("cargo:rerun-if-changed={}", source.display());

    // Preserve the original numbers and commands verbatim. Ordered keys make
    // the compressed ranges deterministic across builds and platforms.
    let input: Manifest = serde_json::from_slice(&fs::read(&source).expect("read glyph outlines"))
        .expect("parse glyph outline manifest");
    let mut data = Vec::new();
    let mut families = BTreeMap::new();
    for (family, entry) in input.families {
        let mut faces = BTreeMap::new();
        for (name, face) in entry.faces {
            let start = data.len();
            let mut encoder = GzEncoder::new(&mut data, Compression::best());
            encoder
                .write_all(face.get().as_bytes())
                .expect("compress face");
            encoder.finish().expect("finish face compression");
            faces.insert(name, [start, data.len()]);
        }
        families.insert(family, json!({ "faces": faces }));
    }
    let index = json!({"version": input.version, "aliases": input.aliases, "families": families});
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("out dir"));
    fs::write(output.join("glyph_faces.bin"), data).expect("write compressed glyph faces");
    fs::write(output.join("glyph_index.json"), index.to_string()).expect("write glyph index");
}
