use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const BASE62: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
pub(crate) const NAV_ID_LEN: usize = 7;

/// Seven base62 characters give about 41.7 bits of entropy. That is enough
/// for navigation IDs while staying short enough to read and paste.
pub(crate) fn short_id(value: &str) -> String {
    if value.len() == NAV_ID_LEN && value.bytes().all(|byte| BASE62.contains(&byte)) {
        return value.to_owned();
    }
    let digest = Sha256::digest(value.as_bytes());
    digest
        .iter()
        .take(NAV_ID_LEN)
        .map(|byte| BASE62[(byte % BASE62.len() as u8) as usize] as char)
        .collect()
}

pub(crate) fn shard(id: &str) -> String {
    id.chars().take(2).collect()
}

/// Directory that owns one media object.
///
/// Media storage keeps the object beside the media in a directory-scoped
/// `.hbgr/objects` folder. Config storage keeps the same object in the central
/// sharded `data` tree.
pub(crate) fn object_dir(
    config_dir: &Path,
    storage: &str,
    media_path: &Path,
    object_key: &str,
) -> PathBuf {
    let id = short_id(object_key);
    if storage == "media" {
        media_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(".hbgr")
            .join("objects")
            .join(&id)
    } else {
        config_dir.join("data").join(shard(&id)).join(&id)
    }
}
