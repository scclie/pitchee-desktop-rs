#[path = "../tools/android-assets/vector.rs"]
mod vector;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{error::Error, fs, path::PathBuf};

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err(
            "usage: import_android_assets <pinned-android-root> <output-assets-directory>".into(),
        );
    }
    let source = PathBuf::from(&args[0]);
    let destination = PathBuf::from(&args[1]);
    let index: Value = serde_json::from_str(include_str!(
        "../tests/fixtures/android-assets/source-index.json"
    ))?;
    let drawable = source.join("app/src/main/res/drawable");
    let mut actual = fs::read_dir(drawable)?
        .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
        .collect::<Result<Vec<_>, _>>()?;
    actual.retain(|name| name.starts_with("ic_") && name.ends_with(".xml"));
    actual.sort();
    let expected: Vec<_> = index["files"]
        .as_array()
        .ok_or("missing source files")?
        .iter()
        .filter_map(|file| {
            file["source"]
                .as_str()
                .filter(|name| name.ends_with(".xml"))
        })
        .map(|name| name.rsplit('/').next().unwrap().to_string())
        .collect();
    if actual != expected {
        return Err("source icon coverage differs from the pinned index".into());
    }
    let mut files = Vec::new();
    let mut outputs = Vec::new();
    for file in index["files"].as_array().ok_or("missing source files")? {
        let path = file["source"].as_str().ok_or("missing source path")?;
        let bytes = fs::read(source.join(path))?;
        if hash(&bytes) != file["sha256"].as_str().ok_or("missing source hash")? {
            return Err(format!("source hash mismatch for {path}").into());
        }
        let name = path.rsplit('/').next().ok_or("missing source name")?;
        let (output, converted) = if path.ends_with(".xml") {
            (
                format!("icons/{}", name.replace(".xml", ".svg")),
                vector::convert(std::str::from_utf8(&bytes)?)?.into_bytes(),
            )
        } else {
            (format!("images/{name}"), bytes)
        };
        files.push(json!({
            "source": path, "url": file["url"], "source_sha256": file["sha256"],
            "output": output, "output_sha256": hash(&converted),
        }));
        outputs.push((output, converted));
    }
    // validate the whole source before creating any output files
    for (name, bytes) in outputs {
        let path = destination.join(name);
        fs::create_dir_all(path.parent().ok_or("missing parent")?)?;
        fs::write(path, bytes)?;
    }
    let manifest = json!({"revision": index["revision"], "files": files});
    fs::write(
        destination.join("android-assets.json"),
        format!("{}\n", serde_json::to_string_pretty(&manifest)?),
    )?;
    Ok(())
}
