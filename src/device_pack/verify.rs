//! Signed manifest + payload. Only the exact manifest bytes are verified.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::ptr::null_mut;
use winapi::shared::bcrypt::*;

pub(super) const PUBLIC: &str = include_str!("../../protocols/device-pack-public.txt");
// 1 MiB of data, Base64 expansion, signed manifest and JSON framing.
pub(super) const LIMIT: usize = 1536 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bundle<'a> {
    manifest: &'a str,
    signature: &'a str,
    data: &'a str,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest<'a> {
    id: &'a str,
    schema: u32,
    revision: u32,
    min_app: &'a str,
    before_app: &'a str,
    bytes: usize,
    sha256: &'a str,
}

fn authenticate(key: &str, raw: &mut [u8], signature: &mut [u8]) -> Result<(), Error> {
    let mut blob = STANDARD.decode(key.trim()).map_err(|_| Error::Signature)?;
    if signature.len() != 64 || blob.len() != 72 || !blob.starts_with(b"ECS1\x20\0\0\0") {
        return Err(Error::Signature);
    }
    let mut hash = [0u8; 32];
    let kind: Vec<u16> = BCRYPT_ECCPUBLIC_BLOB.encode_utf16().chain([0]).collect();
    let mut handle = null_mut();
    // SAFETY: all buffers are bounded above, valid throughout each CNG call,
    // and the imported public key is destroyed on both verification outcomes.
    unsafe {
        if BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            null_mut(),
            0,
            raw.as_mut_ptr(),
            raw.len() as u32,
            hash.as_mut_ptr(),
            32,
        ) < 0
            || BCryptImportKeyPair(
                BCRYPT_ECDSA_P256_ALG_HANDLE,
                null_mut(),
                kind.as_ptr(),
                &mut handle,
                blob.as_mut_ptr(),
                blob.len() as u32,
                0,
            ) < 0
        {
            return Err(Error::Signature);
        }
        let result = BCryptVerifySignature(
            handle,
            null_mut(),
            hash.as_mut_ptr(),
            32,
            signature.as_mut_ptr(),
            64,
            0,
        );
        BCryptDestroyKey(handle);
        if result < 0 {
            return Err(Error::Signature);
        }
    }
    Ok(())
}

fn version(s: &str) -> Result<(u32, u32, u32), Error> {
    let parsed = crate::store::portable::parse_semver(s).ok_or(Error::Invalid)?;
    if s != format!("{}.{}.{}", parsed.0, parsed.1, parsed.2) {
        return Err(Error::Invalid);
    }
    Ok(parsed)
}

pub(super) fn hash(bytes: &[u8]) -> Result<String, Error> {
    crate::store::portable::sha256_hex(bytes).map_err(|_| Error::Invalid)
}

pub(super) fn verify(bytes: &[u8], key: &str, app: &str) -> Result<Catalog, Error> {
    verify_for(bytes, key, app, Channel::Official)
}

pub(super) fn verify_for(bytes: &[u8], key: &str, app: &str, channel: Channel) -> Result<Catalog, Error> {
    if bytes.len() > LIMIT {
        return Err(Error::Invalid);
    }
    let bundle: Bundle = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
    let decode = |s: &str| STANDARD.decode(s).map_err(|_| Error::Invalid);
    let mut raw = decode(bundle.manifest)?;
    if raw.len() > 1024 {
        return Err(Error::Invalid);
    }
    authenticate(key, &mut raw, &mut decode(bundle.signature)?)?;
    let m: Manifest = serde_json::from_slice(&raw).map_err(|_| Error::Invalid)?;
    if m.id != channel.id()
        || m.schema != 1
        || m.revision < BASE
        || m.bytes > PAYLOAD_LIMIT
    {
        return Err(Error::Invalid);
    }
    let app = crate::store::portable::parse_semver(app).ok_or(Error::Incompatible)?;
    if !(version(m.min_app)?..version(m.before_app)?).contains(&app) {
        return Err(Error::Incompatible);
    }
    let payload = decode(bundle.data)?;
    if m.bytes != payload.len() || hash(&payload)? != m.sha256 {
        return Err(Error::Invalid);
    }
    let text = std::str::from_utf8(&payload).map_err(|_| Error::Invalid)?;
    let rules = match channel {
        Channel::Official => Rules::load(text, m.revision),
        Channel::BatteryHub => Rules::load_extension(text, m.revision),
    }.map_err(|_| Error::Conflict)?;
    // An empty signed r1 announces a channel with no additions. Never install it.
    if (m.revision == BASE) != (rules.count() == 0) {
        return Err(Error::Invalid);
    }
    Ok(Catalog {
        revision: m.revision,
        rules: Arc::new(rules),
        fallback: false,
    })
}
