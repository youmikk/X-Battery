//! Anonymous, pull-only OCI transport. The signed bundle is still the authority.
use super::{verify, Error};
use crate::store::{portable::registry_get, Failure};
use serde::Deserialize;

const REPOSITORY: &str = "youmikk/x-battery-device-pack";
pub(super) const CHANNEL: &str = "stable-v2";
const BASELINE: &str = "r1";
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

#[cfg(test)]
pub(super) fn fetch(get: impl FnMut(&str, &str, usize, Option<&str>) -> Result<Vec<u8>, Failure>) -> Result<(&'static str, Vec<u8>), Error> {
    fetch_for(super::Channel::Official, get)
}

fn fetch_for(
    kind: super::Channel,
    mut get: impl FnMut(&str, &str, usize, Option<&str>) -> Result<Vec<u8>, Failure>,
) -> Result<(&'static str, Vec<u8>), Error> {
    let url = format!("https://ghcr.io/token?service=ghcr.io&scope=repository:{REPOSITORY}:pull");
    let raw = get(&url, "application/json", 16384, None).map_err(|_| Error::Network)?;
    let token: Token = serde_json::from_slice(&raw).map_err(|_| Error::Invalid)?;
    let root = format!("https://ghcr.io/v2/{REPOSITORY}");
    let mut manifest_for = |tag: &str| {
        get(
            &format!("{root}/manifests/{tag}"),
            MANIFEST,
            16384,
            Some(&token.token),
        )
    };
    // Older clients keep their existing channel. Only an absent new tag may
    // fall back to the signed empty revision. Never retry a malformed update.
    let tag = match kind {
        super::Channel::Official => CHANNEL,
        super::Channel::BatteryHub => "batteryhub-v1",
    };
    let (channel, raw) = match manifest_for(tag) {
        Ok(raw) => (tag, raw),
        Err(Failure::Windows(404)) if kind == super::Channel::BatteryHub => return Err(Error::Unpublished),
        Err(Failure::Windows(404)) => (
            BASELINE,
            manifest_for(BASELINE).map_err(|e| {
                if e == Failure::Windows(404) {
                    Error::Unpublished
                } else {
                    Error::Network
                }
            })?,
        ),
        Err(_) => return Err(Error::Network),
    };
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
    Ok((channel, bytes))
}
pub(super) fn download() -> Result<(&'static str, Vec<u8>), Error> {
    download_for(super::Channel::Official)
}

pub(super) fn download_for(kind: super::Channel) -> Result<(&'static str, Vec<u8>), Error> {
    let (tag,current) = match kind {
        super::Channel::Official => (CHANNEL,super::snapshot()),
        super::Channel::BatteryHub => ("batteryhub-v1",super::extension::snapshot()),
    };
    if let Some(bytes) = crate::store::portable::accelerated_pack(tag,verify::LIMIT) {
        if verify::verify_for(&bytes,verify::PUBLIC,crate::gui::APP_VERSION,kind)
            .is_ok_and(|pack|pack.revision >= current.revision && pack.rules.extends(&current.rules)) {
            return Ok((tag,bytes));
        }
    }
    let (channel, bytes) = fetch_for(kind, registry_get)?;
    if channel == BASELINE {
        require_baseline(&bytes, verify::PUBLIC, crate::gui::APP_VERSION)?;
    }
    Ok((channel, bytes))
}

fn require_baseline(bytes: &[u8], key: &str, app: &str) -> Result<(), Error> {
    if verify::verify(bytes, key, app)?.revision != super::BASE {
        return Err(Error::Invalid);
    }
    Ok(())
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
                    assert!(url.ends_with("/manifests/stable-v2"));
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
        .map(|(_, bytes)| bytes)
    }
    #[test]
    fn only_a_missing_v2_manifest_can_use_the_signed_empty_baseline() {
        let first = include_bytes!("../../protocols/fixtures/1.json");
        let key = include_str!("../../protocols/fixtures/public.txt");
        let mut requests = Vec::new();
        let (channel, bytes) = fetch(|url, _, _, _| {
            requests.push(url.to_string());
            if url.contains("/token?") {
                Ok(br#"{"token":"test"}"#.to_vec())
            } else if url.ends_with("/manifests/stable-v2") {
                Err(Failure::Windows(404))
            } else if url.ends_with("/manifests/r1") {
                let mut m = manifest();
                m["layers"][0]["size"] = json!(first.len());
                m["layers"][0]["digest"] =
                    json!(format!("sha256:{}", verify::hash(first).unwrap()));
                Ok(serde_json::to_vec(&m).unwrap())
            } else {
                assert!(url.contains("/blobs/sha256:"));
                Ok(first.to_vec())
            }
        })
        .unwrap();
        assert_eq!(requests.len(), 4);
        assert_eq!(channel, "r1");
        require_baseline(&bytes, key, "1.6.0").unwrap();
        assert_eq!(require_baseline(PACK, key, "1.6.0"), Err(Error::Invalid));
        assert_eq!(
            require_baseline(&bytes, verify::PUBLIC, "1.6.0"),
            Err(Error::Signature)
        );
        for code in [403, 429, 500] {
            let response = fetch(|url, _, _, _| {
                if url.contains("/token?") {
                    return Ok(br#"{"token":"test"}"#.to_vec());
                }
                assert!(url.ends_with("/manifests/stable-v2"));
                Err(Failure::Windows(code))
            });
            assert_eq!(response, Err(Error::Network));
        }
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
        assert_eq!(result.0, CHANNEL);
        assert_eq!(result.1.len(), verify::LIMIT);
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

#[test]
fn extension_uses_its_own_tag_and_never_falls_back_to_the_official_channel() {
    let mut calls = 0;
    let result=fetch_for(super::Channel::BatteryHub, |url,_,_,_| {
        calls+=1;
        if calls==1 {return Ok(br#"{"token":"test"}"#.to_vec());}
        assert!(url.ends_with("/manifests/batteryhub-v1"));
        Err(Failure::Windows(404))
    });
    assert_eq!(result,Err(Error::Unpublished));
    assert_eq!(calls,2);
}
