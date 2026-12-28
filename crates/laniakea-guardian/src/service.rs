//! What the guardian process does: keep keys, answer requests.

use std::collections::HashMap;

use laniakea_crypto::backup::BackupHeader;
use laniakea_crypto::container::{Params, StreamKind, decrypt_from_slice, encrypt_to_vec};
use laniakea_crypto::keys::{self, Id, SecretKey, SubkeyPurpose, WRAPPED_LEN, WrapPurpose, WrappedKey};
use laniakea_crypto::master::MasterHeader;
use laniakea_crypto::password::KdfParams;
use laniakea_crypto::zone::ZoneHeader;
use zeroize::Zeroizing;

use crate::{Failure, Kdf, Reply, Request, Stream, from_hex, id_from_hex, to_hex, unpack};

/// The keys of every unlocked zone. `SecretKey` zeroes itself when dropped, so locking
/// a zone, or the process ending, wipes the key.
#[derive(Default)]
pub struct Guardian {
    zones: HashMap<Id, SecretKey>,
    /// The master key M, once the master password has been given (id of its header, the key).
    master: Option<(Id, SecretKey)>,
}

fn params(kdf: Kdf) -> KdfParams {
    KdfParams { m_kib: kdf.m_kib, t: kdf.t, p: kdf.p }
}

fn kind(stream: Stream) -> StreamKind {
    match stream {
        Stream::Content => StreamKind::Content,
        Stream::Thumbnail => StreamKind::Thumbnail,
    }
}

/// What a wrapped file key is bound to, so it opens nowhere else.
fn key_context(zone: &Id, file: &Id) -> Vec<u8> {
    let mut context = zone.to_vec();
    context.extend_from_slice(file);
    context
}

impl Guardian {
    pub fn new() -> Self {
        Self::default()
    }

    /// Answers one request. The payload of a request is secret (a password) or bulk (a file).
    pub fn handle(&mut self, request: Request, payload: Zeroizing<Vec<u8>>) -> (Reply, Vec<u8>) {
        match self.run(request, &payload) {
            Ok(done) => done,
            Err(failure) => (Reply::Failed { failure }, Vec::new()),
        }
    }

    fn zone(&self, hex: &str) -> Result<(Id, &SecretKey), Failure> {
        let id = id_from_hex(hex).ok_or(Failure::BadRequest)?;
        self.zones.get(&id).map(|key| (id, key)).ok_or(Failure::Locked)
    }

    fn file_key(&self, zone: &str, file: &str, wrapped: &str) -> Result<(Id, SecretKey), Failure> {
        let (zone_id, zone_key) = self.zone(zone)?;
        let file_id = id_from_hex(file).ok_or(Failure::BadRequest)?;
        let wrapped: [u8; WRAPPED_LEN] = from_hex(wrapped).and_then(|b| b.try_into().ok()).ok_or(Failure::BadRequest)?;
        let key = keys::unwrap(zone_key, WrapPurpose::FileKey, &key_context(&zone_id, &file_id), &WrappedKey(wrapped)).map_err(|_| Failure::Corrupt)?;
        Ok((file_id, key))
    }

    fn run(&mut self, request: Request, payload: &[u8]) -> Result<(Reply, Vec<u8>), Failure> {
        let done = |bytes: Vec<u8>| Ok((Reply::Done, bytes));
        match request {
            Request::Unlock { header } => {
                let header = ZoneHeader::decode(&from_hex(&header).ok_or(Failure::BadRequest)?).map_err(|_| Failure::BadRequest)?;
                let key = header.unlock_with_password(payload).map_err(|_| Failure::WrongPassword)?;
                self.zones.insert(header.zone_id, key);
                Ok((Reply::Unlocked { zone: to_hex(&header.zone_id) }, Vec::new()))
            }
            Request::CreateMaster { kdf } => {
                let (header, master) = MasterHeader::create(payload, params(kdf)).map_err(|_| Failure::BadRequest)?;
                let id = header.master_id;
                self.master = Some((id, master));
                Ok((Reply::MasterUnlocked { master: to_hex(&id) }, header.encode()))
            }
            Request::UnlockMaster { header } => {
                let header = MasterHeader::decode(&from_hex(&header).ok_or(Failure::BadRequest)?).map_err(|_| Failure::BadRequest)?;
                let master = header.unlock(payload).map_err(|_| Failure::WrongPassword)?;
                self.master = Some((header.master_id, master));
                Ok((Reply::MasterUnlocked { master: to_hex(&header.master_id) }, Vec::new()))
            }
            Request::CreateZone { own_password } => {
                let (_, master) = self.master.as_ref().ok_or(Failure::Locked)?;
                let own = own_password.map(|kdf| (payload, params(kdf)));
                let (header, zone_key) = ZoneHeader::create_with_master(master, own).map_err(|_| Failure::BadRequest)?;
                let id = header.zone_id;
                self.zones.insert(id, zone_key);
                Ok((Reply::Unlocked { zone: to_hex(&id) }, header.encode()))
            }
            Request::UnlockWithMaster { header } => {
                let (_, master) = self.master.as_ref().ok_or(Failure::Locked)?;
                let header = ZoneHeader::decode(&from_hex(&header).ok_or(Failure::BadRequest)?).map_err(|_| Failure::BadRequest)?;
                let key = header.unlock_with_master(master).map_err(|_| Failure::WrongPassword)?;
                self.zones.insert(header.zone_id, key);
                Ok((Reply::Unlocked { zone: to_hex(&header.zone_id) }, Vec::new()))
            }
            Request::Lock { zone } => {
                self.zones.remove(&id_from_hex(&zone).ok_or(Failure::BadRequest)?);
                done(Vec::new())
            }
            Request::LockMaster => {
                self.master = None;
                done(Vec::new())
            }
            Request::LockAll => {
                self.zones.clear();
                self.master = None;
                done(Vec::new())
            }
            Request::NewFileKey { zone, file } => {
                let (zone_id, zone_key) = self.zone(&zone)?;
                let file_id = id_from_hex(&file).ok_or(Failure::BadRequest)?;
                let fresh = SecretKey::generate();
                let wrapped = keys::wrap(zone_key, WrapPurpose::FileKey, &key_context(&zone_id, &file_id), &fresh);
                done(wrapped.0.to_vec())
            }
            Request::Seal { zone, file, stream, key } => {
                let (file_id, file_key) = self.file_key(&zone, &file, &key)?;
                done(encrypt_to_vec(&file_key, file_id, kind(stream), Params::DEFAULT, payload))
            }
            Request::Open { zone, file, stream, key } => {
                let (file_id, file_key) = self.file_key(&zone, &file, &key)?;
                done(decrypt_from_slice(&file_key, &file_id, kind(stream), payload).map_err(|_| Failure::Corrupt)?)
            }
            Request::CreateBackup { master_header, kdf } => {
                let master = MasterHeader::decode(&from_hex(&master_header).ok_or(Failure::BadRequest)?).map_err(|_| Failure::BadRequest)?;
                master.unlock(payload).map_err(|_| Failure::WrongPassword)?;
                let (header, key) = BackupHeader::create(payload, params(kdf)).map_err(|_| Failure::BadRequest)?;
                done([&header.encode()[..], key.expose()].concat())
            }
            Request::OpenBackup { header } => {
                let header = from_hex(&header).and_then(|h| h.try_into().ok()).ok_or(Failure::BadRequest)?;
                let header = BackupHeader::decode(&header).map_err(|_| Failure::BadRequest)?;
                done(header.unlock(payload).map_err(|_| Failure::WrongPassword)?.expose().to_vec())
            }
            Request::ChangeMasterPassword { header, kdf } => {
                let (old, new) = unpack(payload).ok_or(Failure::BadRequest)?;
                let mut header = MasterHeader::decode(&from_hex(&header).ok_or(Failure::BadRequest)?).map_err(|_| Failure::BadRequest)?;
                let master = header.unlock(old).map_err(|_| Failure::WrongPassword)?;
                header.change_password(&master, new, params(kdf)).map_err(|_| Failure::BadRequest)?;
                done(header.encode())
            }
            Request::ChangeZonePassword { header, master_header, kdf } => {
                let (current, new) = unpack(payload).ok_or(Failure::BadRequest)?;
                let mut header = ZoneHeader::decode(&from_hex(&header).ok_or(Failure::BadRequest)?).map_err(|_| Failure::BadRequest)?;
                let zone_key = match header.unlock_with_password(current) {
                    Ok(key) => key,
                    Err(_) => {
                        let master_header = master_header.ok_or(Failure::WrongPassword)?;
                        let master_header = MasterHeader::decode(&from_hex(&master_header).ok_or(Failure::BadRequest)?).map_err(|_| Failure::BadRequest)?;
                        let master = master_header.unlock(current).map_err(|_| Failure::WrongPassword)?;
                        header.unlock_with_master(&master).map_err(|_| Failure::WrongPassword)?
                    }
                };
                match kdf {
                    Some(kdf) => header.set_password(&zone_key, new, params(kdf)).map_err(|_| Failure::BadRequest)?,
                    None => header.clear_password().map_err(|_| Failure::BadRequest)?,
                }
                done(header.encode())
            }
            Request::IndexKey { zone } => {
                let (zone_id, zone_key) = self.zone(&zone)?;
                done(zone_key.derive(SubkeyPurpose::IndexDb, &zone_id).expose().to_vec())
            }
        }
    }
}
