//! What the guardian process does: keep keys, answer requests.

use std::collections::HashMap;
use std::io::Write;

use laniakea_crypto::backup::BackupHeader;
use laniakea_crypto::container::{EncryptWriter, Params, SealedPart, StreamKind, decrypt_from_slice, encrypt_to_vec, open_blocks};
use laniakea_crypto::keys::{self, Id, SecretKey, SubkeyPurpose, WRAPPED_LEN, WrapPurpose, WrappedKey};
use laniakea_crypto::master::MasterHeader;
use laniakea_crypto::password::{KdfParams, SALT_LEN, derive_key};
use laniakea_crypto::zone::ZoneHeader;
use zeroize::Zeroizing;

use crate::{Failure, Kdf, Reply, Request, Stream, from_hex, id_from_hex, to_hex, unpack};

/// How many files can be sealed at once. The service does one at a time; this only bounds what it could leave behind.
const MAX_SEALINGS: usize = 16;
/// Blocks sealed at a time, on several threads: 1 MiB.
const BATCH: usize = 16;

/// A file being sealed in pieces.
struct Sealing {
    zone: Id,
    writer: EncryptWriter<Vec<u8>>,
}

/// The keys of every unlocked zone. `SecretKey` zeroes itself when dropped, so locking
/// a zone, or the process ending, wipes the key.
#[derive(Default)]
pub struct Guardian {
    zones: HashMap<Id, SecretKey>,
    /// The master key M, once the master password has been given (id of its header, the key).
    master: Option<(Id, SecretKey)>,
    /// By an id that is random, so one given by a guardian that died means nothing to the next. They go when their zone locks.
    sealings: HashMap<u64, Sealing>,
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
            Request::Spend { kdf } => {
                derive_key(payload, &[0; SALT_LEN], &params(kdf)).map_err(|_| Failure::BadRequest)?;
                done(Vec::new())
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
            Request::AdoptZone { header } => {
                let (_, master) = self.master.as_ref().ok_or(Failure::Locked)?;
                let mut header = ZoneHeader::decode(&from_hex(&header).ok_or(Failure::BadRequest)?).map_err(|_| Failure::BadRequest)?;
                let key = self.zones.get(&header.zone_id).ok_or(Failure::Locked)?;
                header.set_master(key, master);
                done(header.encode())
            }
            Request::Lock { zone } => {
                let zone = id_from_hex(&zone).ok_or(Failure::BadRequest)?;
                self.zones.remove(&zone);
                self.sealings.retain(|_, sealing| sealing.zone != zone);
                done(Vec::new())
            }
            Request::LockMaster => {
                self.master = None;
                done(Vec::new())
            }
            Request::LockAll => {
                self.zones.clear();
                self.sealings.clear();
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
            Request::Rewrap { zone, to, file, key } => {
                let (file_id, file_key) = self.file_key(&zone, &file, &key)?;
                let (to_id, to_key) = self.zone(&to)?;
                done(keys::wrap(to_key, WrapPurpose::FileKey, &key_context(&to_id, &file_id), &file_key).0.to_vec())
            }
            Request::Seal { zone, file, stream, key } => {
                let (file_id, file_key) = self.file_key(&zone, &file, &key)?;
                done(encrypt_to_vec(&file_key, file_id, kind(stream), Params::DEFAULT, payload))
            }
            Request::Open { zone, file, stream, key } => {
                let (file_id, file_key) = self.file_key(&zone, &file, &key)?;
                done(decrypt_from_slice(&file_key, &file_id, kind(stream), payload).map_err(|_| Failure::Corrupt)?)
            }
            Request::SealBegin { zone, file, key } => {
                if self.sealings.len() >= MAX_SEALINGS {
                    return Err(Failure::BadRequest);
                }
                let (file_id, file_key) = self.file_key(&zone, &file, &key)?;
                let writer = EncryptWriter::new(Vec::new(), &file_key, file_id, StreamKind::Content, Params::DEFAULT).map_err(|_| Failure::Internal)?;
                let zone = id_from_hex(&zone).ok_or(Failure::BadRequest)?;
                let id: [u8; 8] = keys::new_id()[..8].try_into().map_err(|_| Failure::Internal)?;
                self.sealings.insert(u64::from_le_bytes(id), Sealing { zone, writer: writer.with_batch(BATCH) });
                done(id.to_vec())
            }
            Request::SealMore { sealing } => {
                let writer = &mut self.sealings.get_mut(&sealing).ok_or(Failure::Locked)?.writer;
                writer.write_all(payload).map_err(|_| Failure::Internal)?;
                done(std::mem::take(writer.get_mut()))
            }
            Request::SealEnd { sealing } => {
                let mut writer = self.sealings.remove(&sealing).ok_or(Failure::Locked)?.writer;
                writer.write_all(payload).map_err(|_| Failure::Internal)?;
                done(writer.finish().map_err(|_| Failure::Internal)?)
            }
            Request::SealDrop { sealing } => {
                self.sealings.remove(&sealing);
                done(Vec::new())
            }
            Request::OpenBlocks { zone, file, key, header, len, first } => {
                let (file_id, file_key) = self.file_key(&zone, &file, &key)?;
                let header = from_hex(&header).ok_or(Failure::BadRequest)?;
                let part = SealedPart { header: &header, container_len: len, first, blocks: payload };
                done(open_blocks(&file_key, &file_id, StreamKind::Content, part).map_err(|_| Failure::Corrupt)?)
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
