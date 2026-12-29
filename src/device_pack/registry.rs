//! Anonymous, pull-only OCI transport. The signed bundle is still the authority.
use super::{verify, Error};
use crate::store::{portable::registry_get, Failure};
use serde::Deserialize;

const REPOSITORY: &str = "youmikk/x-battery-device-pack";
const MANIFEST: &str = "application/vnd.oci.image.manifest.v1+json";
const TYPE: &str = "application/vnd.x-battery.device-pack.v1+json";

#[derive(Deserialize)]
struct Token {
    token: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    schema_version: u32,
    media_type: String,
    artifact_type: String,
    layers: Vec<Layer>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Layer {
    media_type: String,
    size: usize,
    digest: String,
}

fn fetch(
    mut get: impl FnMut(&str, &str, usize, Option<&str>) -> Result<Vec<u8>, Failure>,
) -> Result<Vec<u8>, Error> {
    let url = format!("https://ghcr.io/token?service=ghcr.io&scope=repository:{REPOSITORY}:pull");
    let raw = get(&url, "application/json", 16384, None).map_err(|_| Error::Network)?;
    let token: Token = serde_json::from_slice(&raw).map_err(|_| Error::Invalid)?;
    let root = format!("https://ghcr.io/v2/{REPOSITORY}");
    let raw = get(
        &format!("{root}/manifests/stable-v1"),
        MANIFEST,
        16384,
        Some(&token.token),
    )
    .map_err(|e| {
        if e == Failure::Windows(404) {
            Error::Unpublished
        } else {
            Error::Network
        }
    })?;
    let manifest: Manifest = serde_json::from_slice(&raw).map_err(|_| Error::Invalid)?;
    let [layer] = manifest.layers.as_slice() else {
        return Err(Error::Invalid);
    };
    let digest = layer.digest.strip_prefix("sha256:").ok_or(Error::Invalid)?;
    if manifest.schema_version != 2
        || manifest.media_type != MANIFEST
        || manifest.artifact_type != TYPE
        || layer.media_type != TYPE
        || !(1..=verify::LIMIT).contains(&layer.size)
        || digest.len() != 64
        || !digest.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(Error::Invalid);
    }
    let bytes = get(
        &format!("{root}/blobs/{}", layer.digest),
        "application/octet-stream",
        layer.size,
        Some(&token.token),
    )
    .map_err(|_| Error::Network)?;
    if bytes.len() != layer.size || verify::hash(&bytes)? != digest {
        return Err(Error::Invalid);
    }
    Ok(bytes)
}
pub(super) fn download() -> Result<Vec<u8>, Error> {
    fetch(registry_get)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    const PACK: &[u8] = include_bytes!("../../protocols/fixtures/2.json");
    fn manifest() -> Value {
        json!({"schemaVersion":2,"mediaType":MANIFEST,"artifactType":TYPE,
            "layers":[{"mediaType":TYPE,"size":PACK.len(),"digest":format!("sha256:{}",verify::hash(PACK).unwrap())}]})
    }
    fn simulate(meta: Value, allow_blob: bool) -> Result<Vec<u8>, Error> {
        let mut calls = 0;
        fetch(|url, accept, limit, token| {
            calls += 1;
            match calls {
                1 => {
                    assert!(url.ends_with("scope=repository:youmikk/x-battery-device-pack:pull"));
                    assert_eq!(token, None);
                    Ok(br#"{"token":"test"}"#.to_vec())
                }
                2 => {
                    assert!(url.ends_with("/manifests/stable-v1"));
                    assert_eq!(accept, MANIFEST);
                    assert_eq!(token, Some("test"));
                    Ok(serde_json::to_vec(&meta).unwrap())
                }
                3 if allow_blob => {
                    assert!(url.starts_with(
                        "https://ghcr.io/v2/youmikk/x-battery-device-pack/blobs/sha256:"
                    ));
                    assert!(limit <= verify::LIMIT);
                    assert_eq!(token, Some("test"));
                    Ok(PACK.to_vec())
                }
                _ => panic!("unexpected request"),
            }
        })
    }
    #[test]
    fn fetches_only_the_bounded_layer_and_checks_digest() {
        let mut m = manifest();
        let bytes = simulate(m.clone(), true).unwrap();
        assert_eq!(bytes, PACK);
        assert!(verify::verify(&bytes, verify::PUBLIC, "1.6.0").is_err());
        m["layers"][0]["size"] = json!(PACK.len() + 1);
        assert_eq!(simulate(m, true), Err(Error::Invalid));
        let mut m = manifest();
        m["layers"][0]["digest"] = json!(format!("sha256:{}", "a".repeat(64)));
        assert_eq!(simulate(m, true), Err(Error::Invalid));
    }
    #[test]
    fn accepts_full_size_layer_without_relaxing_metadata_limits() {
        let bytes = vec![b' '; verify::LIMIT];
        let mut meta = manifest();
        meta["layers"][0]["size"] = json!(bytes.len());
        meta["layers"][0]["digest"] = json!(format!("sha256:{}", verify::hash(&bytes).unwrap()));
        let result = fetch(|url, _, limit, _| {
            if url.contains("/blobs/") {
                assert_eq!(limit, bytes.len());
                Ok(bytes.clone())
            } else {
                assert_eq!(limit, 16384);
                if url.contains("/manifests/") {
                    Ok(serde_json::to_vec(&meta).unwrap())
                } else {
                    Ok(br#"{"token":"test"}"#.to_vec())
                }
            }
        })
        .unwrap();
        assert_eq!(result.len(), verify::LIMIT);
    }

    #[test]
    fn malformed_manifests_never_start_a_blob_download() {
        for (key, value) in [
            ("size", json!(0)),
            ("size", json!(verify::LIMIT + 1)),
            ("digest", json!("sha256:../x")),
            ("mediaType", json!("application/zip")),
        ] {
            let mut m = manifest();
            m["layers"][0][key] = value;
            assert_eq!(simulate(m, false), Err(Error::Invalid));
        }
        let mut m = manifest();
        m["layers"] = json!([m["layers"][0], m["layers"][0]]);
        assert_eq!(simulate(m, false), Err(Error::Invalid));
        let mut m = manifest();
        m["artifactType"] = json!("unknown");
        assert_eq!(simulate(m, false), Err(Error::Invalid));
    }
}
