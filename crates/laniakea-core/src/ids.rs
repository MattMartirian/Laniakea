//! Opaque ids for folders and items (INV-S11): random, so they say nothing
//! about names, order or how many things exist.

use crate::model::ZoneKind;

/// Id of the Public zone's root folder. The UI knows zone roots by these ids.
pub const PUBLIC_ROOT: &str = "zone-public";
/// Id the UI uses for the Private zone root.
pub const PRIVATE_ROOT: &str = "zone-private";
/// Root of the Hidden zone. It only ever appears inside that zone's encrypted index and while it is open.
pub const HIDDEN_ROOT: &str = "zone-hidden";

/// The root folder id of a zone. That of a folder with a password of its own is the id the folder has where it is.
pub fn root_id(kind: ZoneKind) -> String {
    match kind {
        ZoneKind::Public => PUBLIC_ROOT.to_owned(),
        ZoneKind::Private => PRIVATE_ROOT.to_owned(),
        ZoneKind::Hidden => HIDDEN_ROOT.to_owned(),
        ZoneKind::Vault(id) => id.to_string(),
    }
}

#[cfg(test)]
pub(crate) fn root_of(kind: ZoneKind) -> &'static str {
    root_id(kind).leak()
}

/// A new random id: 16 bytes as lowercase hex.
pub fn new_id() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("the OS random source must work");
    hex(&bytes)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 0x0f) as usize] as char);
    }
    out
}

/// True for the root of a protected zone. Not a valid id for items or for Public queries.
pub fn is_zone_root(id: &str) -> bool {
    id == PRIVATE_ROOT || id == HIDDEN_ROOT
}

/// True for strings that look like ids this library hands out. Anything else
/// is rejected before it reaches a query or a path.
pub fn is_valid_id(id: &str) -> bool {
    id == PUBLIC_ROOT || (id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_ids_are_valid_and_distinct() {
        let a = new_id();
        let b = new_id();
        assert!(is_valid_id(&a));
        assert_ne!(a, b);
    }

    #[test]
    fn rejects_anything_else() {
        assert!(is_valid_id(PUBLIC_ROOT));
        assert!(!is_valid_id(PRIVATE_ROOT));
        assert!(!is_valid_id("../etc"));
        assert!(!is_valid_id(&"A".repeat(32)));
    }
}
