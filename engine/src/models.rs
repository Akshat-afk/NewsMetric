//! The language models: downloaded once, from fixed versions, and checked before use.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest as _, Sha256};

use crate::embed::Failure;
use crate::log;

pub struct Model {
    repository: &'static str,
    version: &'static str,
    /// name, size, SHA-256
    files: &'static [(&'static str, u64, &'static str)],
}

pub const MEANING: Model = Model {
    repository: "Qdrant/all-MiniLM-L6-v2-onnx",
    version: "d13954661f83248295ba75c1ed411eef3b7b936e",
    files: &[
        ("model.onnx", 90_387_630, "bbd7b466f6d58e646fdc2bd5fd67b2f5e93c0b687011bd4548c420f7bd46f0c5"),
        ("tokenizer.json", 711_649, "851ca67100d372ca3ae031a6abd168f53489eebfd7d89523f35c5c9b4d372c3c"),
    ],
};

/// The Opus-MT models (Helsinki-NLP, Apache 2.0). Hindi was tried and left out: it invents things, see docs/EVIDENCE.md.
pub fn translation(language: &str) -> Option<Model> {
    let (repository, version, files): (_, _, &'static [_]) = match language {
        "es" => ("Xenova/opus-mt-es-en", "eadfd7c658a9d8929ac3b8e996b68a68e2c7d480", &[
            ("onnx/encoder_model_quantized.onnx", 52_899_742, "c01e70f8455efc350831aa2af7ed187b16829241f0018ba07d1ba643a391bc18"),
            ("onnx/decoder_model_merged_quantized.onnx", 60_212_804, "4cd91ab30240d295ce907b5100826031838c672005e57e524d711122d75605fa"),
            ("tokenizer.json", 6_262_682, "285eb29e7155ee48851a77960797813f86a125f70d2c1a124f613f1fbd2b19c3"),
            ("config.json", 1433, "fab3a7f93185bc5aa7b419f6a1e6e74d98c8f2a506c94493d3019bf46da3478d"),
        ]),
        "ar" => ("Xenova/opus-mt-ar-en", "09c7556866400dcc53562ba8d7035119e7d9a2c1", &[
            ("onnx/encoder_model_quantized.onnx", 51_790_238, "d9b0d612acff86cf87634b49bda566d1ef39b312837de549786ea18fecefc708"),
            ("onnx/decoder_model_merged_quantized.onnx", 59_094_632, "cdb25ae736afe9d48035b0ea311ab4b25f315810fab7f3c6f6cb0d8d87af35fa"),
            ("tokenizer.json", 6_734_647, "86c78b55d2428e4479e21ce4c27266f7c5e1d52bcabcadff29bfda77f6ad3200"),
            ("config.json", 1376, "451ee0da95b01fe58d78f05c47e9ad89f0a17a4c03dcecb389136a12248ef9aa"),
        ]),
        "fr" => ("Xenova/opus-mt-fr-en", "6b166a182780e118c997879d0ad5be4b53671644", &[
            ("onnx/encoder_model_quantized.onnx", 50_090_398, "e727cb26ac6bf816394c49671af69c9ae5798868fed1e40849872415dffc1772"),
            ("onnx/decoder_model_merged_quantized.onnx", 57_381_512, "73bc7ac8e29c42e6f212ebcc29a2991d3646a04aabb642c0036aa54b40e4e1a9"),
            ("tokenizer.json", 5_637_839, "8391785c1a2139e7af4678571ccd8dc654ecbb72e4be186940f65d7c604f0246"),
            ("config.json", 1411, "6c2851f154d7b88c7767e4fdcf8a5694a36a456bfa6cbcde1b13fdbade3b56f6"),
        ]),
        _ => return None,
    };
    Some(Model { repository, version, files })
}

fn set(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// NEWSMETRIC_MODELS, or the usual place for files that can be fetched again.
fn home() -> Result<PathBuf, Failure> {
    set("NEWSMETRIC_MODELS").or_else(|| set("XDG_CACHE_HOME").or_else(|| set("LOCALAPPDATA")).or_else(|| Some(set("HOME")?.join(".cache"))).map(|p| p.join("newsmetric")))
        .ok_or_else(|| "Set NEWSMETRIC_MODELS to a folder for the language models".into())
}

/// The folder with the model's files. What is missing is downloaded first.
pub fn folder(model: &Model) -> Result<PathBuf, Failure> {
    folder_in(&home()?, model, "https://huggingface.co")
}

fn folder_in(home: &Path, model: &Model, site: &str) -> Result<PathBuf, Failure> {
    let folder = home.join(model.repository.replace('/', "--")).join(model.version);
    let missing: Vec<_> = model.files.iter().filter(|(name, size, _)| std::fs::metadata(folder.join(name)).map_or(true, |m| m.len() != *size)).collect();
    if !missing.is_empty() {
        log(format!("Downloading the language model {}, {} MB. This happens once", model.repository, missing.iter().map(|f| f.1).sum::<u64>().div_ceil(1_000_000)));
    }
    for (name, size, sum) in missing {
        download(&format!("{site}/{}/resolve/{}/{name}", model.repository, model.version), &folder.join(name), *size, sum)
            .map_err(|e| format!("The language model {} could not be downloaded: {e}", model.repository))?;
    }
    Ok(folder)
}

/// Written under another name first, so that a broken download is never taken for a model.
fn download(url: &str, to: &Path, size: u64, sum: &str) -> Result<(), Failure> {
    std::fs::create_dir_all(to.parent().ok_or("no folder")?)?;
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(20))).timeout_global(Some(Duration::from_secs(3600))).build().into();
    let mut answer = agent.get(url).call()?;
    let mut body = answer.body_mut().as_reader().take(size + 1);
    let part = to.with_extension(format!("part-{}", std::process::id()));
    let (mut file, mut hash, mut total, mut buffer) = (std::fs::File::create(&part)?, Sha256::new(), 0u64, vec![0; 1 << 16]);
    let read = loop {
        match body.read(&mut buffer) {
            Ok(0) => break Ok(()),
            Ok(n) => {
                hash.update(&buffer[..n]);
                total += n as u64;
                if let Err(e) = file.write_all(&buffer[..n]) { break Err(e) }
            }
            Err(e) => break Err(e),
        }
    };
    let found: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let good = read.map_err(Failure::from).and_then(|()| if total == size && found == sum { Ok(()) } else { Err("the file is not the expected one".into()) });
    good.and_then(|()| Ok(std::fs::rename(&part, to)?)).inspect_err(|_| { std::fs::remove_file(&part).ok(); })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// Answers every request with "hello".
    fn site() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || for mut stream in listener.incoming().flatten() {
            let mut request = [0; 2048];
            stream.read(&mut request).ok();
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello").ok();
        });
        address
    }

    #[test]
    fn a_model_is_kept_only_when_it_is_the_right_one() {
        const HELLO: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        let (home, site) = (std::env::temp_dir().join(format!("newsmetric-models-{}", std::process::id())), site());
        let good = Model { repository: "a/b", version: "1", files: &[("onnx/m.onnx", 5, HELLO)] };
        let folder = folder_in(&home, &good, &site).unwrap();
        assert_eq!(std::fs::read(folder.join("onnx/m.onnx")).unwrap(), b"hello");
        assert_eq!(folder_in(&home, &good, "http://127.0.0.1:1").unwrap(), folder, "asked for once");
        for bad in [Model { repository: "a/c", version: "1", files: &[("m.onnx", 5, "00")] }, Model { repository: "a/d", version: "1", files: &[("m.onnx", 4, HELLO)] }] {
            assert!(folder_in(&home, &bad, &site).is_err());
            assert_eq!(std::fs::read_dir(home.join(bad.repository.replace('/', "--")).join("1")).unwrap().count(), 0, "nothing stays behind");
        }
        std::fs::remove_dir_all(home).unwrap();
    }
}
