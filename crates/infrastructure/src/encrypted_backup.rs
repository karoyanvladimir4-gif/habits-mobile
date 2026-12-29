//! Passphrase-encrypted backups.
//!
//! Format of a `.hbk` file (all integers little-endian):
//!
//! ```text
//! magic "HABITSBK" (8) | version 1 (1) | m_cost KiB u32 | t_cost u32 | p_cost u32
//! salt (16) | XChaCha20 nonce (24) | ciphertext + Poly1305 tag
//! ```
//!
//! The key is derived with Argon2id (RFC 9106) using a fresh random salt; the
//! plaintext is encrypted with XChaCha20-Poly1305 (RFC 8439 construction with
//! an extended 192-bit nonce). The whole header is authenticated as additional
//! data, so tampering with the KDF parameters, salt or nonce is detected before
//! anything is decrypted. No cryptographic primitives are implemented here:
//! only audited crates (`argon2`, `chacha20poly1305`) are used, and secret
//! buffers are wiped with `zeroize` after use.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead as _, KeyInit as _, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use chrono::Utc;
use habits_application::ports::{BackupError, BackupInfo, RestoreOutcome};
use habits_domain::RepositoryError;
use rand::RngCore as _;
use thiserror::Error;
use zeroize::Zeroizing;

use crate::backup::{SqliteBackupService, snapshot_to_file, verify_backup_file};
use crate::db::SqliteDatabase;
use crate::error::map_sqlite_error;

const MAGIC: &[u8; 8] = b"HABITSBK";
const FORMAT_VERSION: u8 = 1;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 24;
const KEY_LEN: usize = 32;
const HEADER_LEN: usize = 8 + 1 + 4 + 4 + 4 + SALT_LEN + NONCE_LEN;
const TAG_LEN: usize = 16;

/// Argon2id parameters: 19 MiB memory (OWASP minimum), 2 passes, 1 lane.
const DEFAULT_M_COST_KIB: u32 = 19 * 1024;
const DEFAULT_T_COST: u32 = 2;
const DEFAULT_P_COST: u32 = 1;
const MIN_M_COST_KIB: u32 = 8 * 1024;
const MAX_M_COST_KIB: u32 = 256 * 1024;
const MAX_T_COST: u32 = 10;
const MAX_P_COST: u32 = 4;

/// Minimum passphrase length for creating an encrypted backup.
pub const MIN_PASSPHRASE_CHARS: usize = 8;
/// Upper bound for an encrypted backup file read into memory (512 MiB).
pub const MAX_ENCRYPTED_FILE_BYTES: u64 = 512 * 1024 * 1024;
/// File extension of encrypted backups.
pub const ENCRYPTED_EXTENSION: &str = "hbk";

#[derive(Debug, Error)]
pub enum EncryptedBackupError {
    #[error("пароль слишком короткий: нужно не меньше {MIN_PASSPHRASE_CHARS} символов")]
    WeakPassphrase,
    #[error("неверный пароль или файл зашифрованной копии повреждён")]
    Authentication,
    #[error("файл зашифрованной копии повреждён: {0}")]
    Format(&'static str),
    #[error("файл зашифрованной копии слишком большой")]
    TooLarge,
    #[error("файл не найден: {0}")]
    NotFound(String),
    #[error("ошибка резервного копирования: {0}")]
    Backup(#[from] BackupError),
    #[error("ошибка ввода-вывода: {0}")]
    Io(#[from] std::io::Error),
    #[error("ошибка базы данных: {0}")]
    Database(String),
}

impl From<RepositoryError> for EncryptedBackupError {
    fn from(error: RepositoryError) -> Self {
        Self::Database(error.to_string())
    }
}

/// Derives a 256-bit key from `passphrase` and `salt` with Argon2id.
fn derive_key(
    passphrase: &str,
    salt: &[u8],
    m_cost: u32,
    t_cost: u32,
    p_cost: u32,
) -> Result<Zeroizing<[u8; KEY_LEN]>, EncryptedBackupError> {
    let params = Params::new(m_cost, t_cost, p_cost, Some(KEY_LEN))
        .map_err(|_| EncryptedBackupError::Format("некорректные параметры KDF"))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new([0_u8; KEY_LEN]);
    argon2
        .hash_password_into(passphrase.as_bytes(), salt, &mut *key)
        .map_err(|_| EncryptedBackupError::Format("не удалось вычислить ключ"))?;
    Ok(key)
}

/// Encrypts `plaintext` with a passphrase into the self-describing `.hbk`
/// container. A fresh salt and nonce are generated for every call.
pub fn encrypt_bytes(passphrase: &str, plaintext: &[u8]) -> Result<Vec<u8>, EncryptedBackupError> {
    if passphrase.chars().count() < MIN_PASSPHRASE_CHARS {
        return Err(EncryptedBackupError::WeakPassphrase);
    }
    let mut salt = [0_u8; SALT_LEN];
    let mut nonce = [0_u8; NONCE_LEN];
    let mut rng = rand::rngs::OsRng;
    rng.fill_bytes(&mut salt);
    rng.fill_bytes(&mut nonce);

    let mut header = Vec::with_capacity(HEADER_LEN);
    header.extend_from_slice(MAGIC);
    header.push(FORMAT_VERSION);
    header.extend_from_slice(&DEFAULT_M_COST_KIB.to_le_bytes());
    header.extend_from_slice(&DEFAULT_T_COST.to_le_bytes());
    header.extend_from_slice(&DEFAULT_P_COST.to_le_bytes());
    header.extend_from_slice(&salt);
    header.extend_from_slice(&nonce);

    let key = derive_key(
        passphrase,
        &salt,
        DEFAULT_M_COST_KIB,
        DEFAULT_T_COST,
        DEFAULT_P_COST,
    )?;
    let cipher = XChaCha20Poly1305::new(Key::from_slice(&*key));
    let ciphertext = cipher
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: plaintext,
                aad: &header,
            },
        )
        .map_err(|_| EncryptedBackupError::Format("не удалось зашифровать данные"))?;

    let mut output = Vec::with_capacity(HEADER_LEN + ciphertext.len());
    output.extend_from_slice(&header);
    output.extend_from_slice(&ciphertext);
    Ok(output)
}

/// Decrypts and authenticates a `.hbk` container produced by [`encrypt_bytes`].
pub fn decrypt_bytes(
    passphrase: &str,
    container: &[u8],
) -> Result<Zeroizing<Vec<u8>>, EncryptedBackupError> {
    if container.len() < HEADER_LEN + TAG_LEN {
        return Err(EncryptedBackupError::Format("файл слишком короткий"));
    }
    if &container[..8] != MAGIC {
        return Err(EncryptedBackupError::Format("неизвестный формат файла"));
    }
    if container[8] != FORMAT_VERSION {
        return Err(EncryptedBackupError::Format(
            "неподдерживаемая версия формата",
        ));
    }
    let read_u32 = |offset: usize| -> u32 {
        u32::from_le_bytes([
            container[offset],
            container[offset + 1],
            container[offset + 2],
            container[offset + 3],
        ])
    };
    let m_cost = read_u32(9);
    let t_cost = read_u32(13);
    let p_cost = read_u32(17);
    // Reject hostile KDF parameters before spending memory or CPU on them.
    if !(MIN_M_COST_KIB..=MAX_M_COST_KIB).contains(&m_cost)
        || !(1..=MAX_T_COST).contains(&t_cost)
        || !(1..=MAX_P_COST).contains(&p_cost)
    {
        return Err(EncryptedBackupError::Format(
            "параметры KDF вне допустимых границ",
        ));
    }
    let salt = &container[21..21 + SALT_LEN];
    let nonce = &container[21 + SALT_LEN..HEADER_LEN];
    let header = &container[..HEADER_LEN];
    let ciphertext = &container[HEADER_LEN..];

    let key = derive_key(passphrase, salt, m_cost, t_cost, p_cost)?;
    let cipher = XChaCha20Poly1305::new(Key::from_slice(&*key));
    let plaintext = cipher
        .decrypt(
            XNonce::from_slice(nonce),
            Payload {
                msg: ciphertext,
                aad: header,
            },
        )
        .map_err(|_| EncryptedBackupError::Authentication)?;
    Ok(Zeroizing::new(plaintext))
}

/// Creates, verifies and restores passphrase-encrypted database backups.
///
/// Plain SQLite snapshots are never left on disk by this service: the temporary
/// snapshot used during export lives in the private backup directory only for
/// the duration of the call and is removed afterwards.
#[derive(Clone)]
pub struct EncryptedBackupService {
    db: SqliteDatabase,
    work_dir: PathBuf,
}

impl EncryptedBackupService {
    #[must_use]
    pub fn new(db: &SqliteDatabase, work_dir: impl Into<PathBuf>) -> Self {
        Self {
            db: db.clone(),
            work_dir: work_dir.into(),
        }
    }

    /// Writes an encrypted snapshot of the live database to `destination`.
    /// The file is written atomically (temporary sibling + rename).
    pub fn export_encrypted(
        &self,
        destination: &Path,
        passphrase: &str,
    ) -> Result<PathBuf, EncryptedBackupError> {
        if passphrase.chars().count() < MIN_PASSPHRASE_CHARS {
            return Err(EncryptedBackupError::WeakPassphrase);
        }
        if self.db.path().is_none() {
            return Err(EncryptedBackupError::Backup(BackupError::Unsupported));
        }
        fs::create_dir_all(&self.work_dir)?;
        let stamp = Utc::now().format("%Y%m%d-%H%M%S-%3f");
        let temp_snapshot = self
            .work_dir
            .join(format!(".plain-export-{stamp}-{}.tmp", std::process::id()));
        let snapshot_result = self.db.with_connection(|source| {
            snapshot_to_file(source, &temp_snapshot).map_err(map_sqlite_error)
        });
        if let Err(error) = snapshot_result {
            let _ = fs::remove_file(&temp_snapshot);
            return Err(error.into());
        }
        let plaintext = match fs::read(&temp_snapshot) {
            Ok(bytes) => Zeroizing::new(bytes),
            Err(error) => {
                let _ = fs::remove_file(&temp_snapshot);
                return Err(error.into());
            }
        };
        let _ = fs::remove_file(&temp_snapshot);

        let encrypted = encrypt_bytes(passphrase, &plaintext)?;
        if let Some(parent) = destination.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let temp_destination = destination
            .with_extension(format!("{ENCRYPTED_EXTENSION}.part-{}", std::process::id()));
        let written = (|| -> Result<(), std::io::Error> {
            let mut file = fs::File::create(&temp_destination)?;
            file.write_all(&encrypted)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp_destination, destination)
        })();
        if let Err(error) = written {
            let _ = fs::remove_file(&temp_destination);
            return Err(error.into());
        }
        tracing::info!(file = %destination.display(), "encrypted backup written");
        Ok(destination.to_path_buf())
    }

    /// Decrypts `source`, verifies the SQLite snapshot and restores it into
    /// the live database with the same safety net as a plain restore (verified
    /// staging copy, pre-restore snapshot, rollback on failure).
    pub fn restore_encrypted(
        &self,
        source: &Path,
        passphrase: &str,
    ) -> Result<RestoreOutcome, EncryptedBackupError> {
        let metadata = fs::metadata(source).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                EncryptedBackupError::NotFound(source.display().to_string())
            } else {
                EncryptedBackupError::Io(error)
            }
        })?;
        if metadata.len() > MAX_ENCRYPTED_FILE_BYTES {
            return Err(EncryptedBackupError::TooLarge);
        }
        let container = fs::read(source)?;
        let plaintext = decrypt_bytes(passphrase, &container)?;

        fs::create_dir_all(&self.work_dir)?;
        let stamp = Utc::now().format("%Y%m%d-%H%M%S-%3f");
        let staging_sqlite = self
            .work_dir
            .join(format!(".restore-enc-{stamp}-{}.tmp", std::process::id()));
        if let Err(error) = fs::write(&staging_sqlite, &*plaintext) {
            let _ = fs::remove_file(&staging_sqlite);
            return Err(error.into());
        }
        drop(plaintext);

        let id = source
            .file_stem()
            .and_then(|stem| stem.to_str())
            .filter(|stem| !stem.is_empty())
            .unwrap_or("encrypted-backup");
        let outcome = if verify_backup_file(&staging_sqlite) {
            let backups = SqliteBackupService::new(self.db.clone(), self.work_dir.clone());
            backups.restore_snapshot_file(&staging_sqlite, id)
        } else {
            Err(BackupError::Invalid(
                id.to_owned(),
                "integrity or schema check failed after decryption".to_owned(),
            ))
        };
        let _ = fs::remove_file(&staging_sqlite);
        outcome.map_err(EncryptedBackupError::from)
    }
}

/// Lists encrypted backup files in `directory`, newest first.
#[must_use]
pub fn list_encrypted_backups(directory: &Path) -> Vec<BackupInfo> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut files: Vec<BackupInfo> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().and_then(|extension| extension.to_str()) == Some(ENCRYPTED_EXTENSION)
        })
        .filter_map(|path| {
            let metadata = fs::metadata(&path).ok()?;
            let id = path.file_stem()?.to_str()?.to_owned();
            Some(BackupInfo {
                id,
                created_at: metadata
                    .modified()
                    .map_or_else(|_| Utc::now(), chrono::DateTime::<Utc>::from),
                size_bytes: metadata.len(),
                path,
            })
        })
        .collect();
    files.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| b.id.cmp(&a.id))
    });
    files
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone as _;
    use habits_domain::habit::{Habit, HabitSchedule};
    use habits_domain::ports::HabitRepository;
    use habits_domain::values::{HabitName, TargetAmount};
    use tempfile::tempdir;

    use super::*;
    use crate::repositories::SqliteRepositories;

    #[test]
    fn round_trip_encrypts_and_decrypts() {
        let plaintext = b"SQLite format 3\0secret diary contents".repeat(64);
        let sealed = encrypt_bytes("correct horse battery", &plaintext).unwrap();
        assert_eq!(&sealed[..8], b"HABITSBK");
        assert!(
            !sealed
                .windows(15)
                .any(|window| window == b"SQLite format 3"),
            "plaintext header must not leak into the encrypted file"
        );
        let opened = decrypt_bytes("correct horse battery", &sealed).unwrap();
        assert_eq!(&*opened, &plaintext);
    }

    #[test]
    fn every_encryption_uses_a_fresh_salt_and_nonce() {
        let first = encrypt_bytes("passphrase-1", b"same input").unwrap();
        let second = encrypt_bytes("passphrase-1", b"same input").unwrap();
        assert_ne!(first, second, "identical ciphertext would leak equality");
    }

    #[test]
    fn wrong_passphrase_is_rejected() {
        let sealed = encrypt_bytes("passphrase-1", b"secret").unwrap();
        assert!(matches!(
            decrypt_bytes("passphrase-2", &sealed),
            Err(EncryptedBackupError::Authentication)
        ));
    }

    #[test]
    fn tampering_with_body_or_header_is_detected() {
        let sealed = encrypt_bytes("passphrase-1", b"secret payload").unwrap();
        let mut body_tampered = sealed.clone();
        let last = body_tampered.len() - 5;
        body_tampered[last] ^= 0x01;
        assert!(matches!(
            decrypt_bytes("passphrase-1", &body_tampered),
            Err(EncryptedBackupError::Authentication)
        ));

        let mut header_tampered = sealed.clone();
        header_tampered[21] ^= 0x01; // salt byte
        assert!(matches!(
            decrypt_bytes("passphrase-1", &header_tampered),
            Err(EncryptedBackupError::Authentication)
        ));

        let mut version_tampered = sealed.clone();
        version_tampered[8] = 9;
        assert!(matches!(
            decrypt_bytes("passphrase-1", &version_tampered),
            Err(EncryptedBackupError::Format(_))
        ));
    }

    #[test]
    fn weak_passphrase_and_truncated_files_are_rejected() {
        assert!(matches!(
            encrypt_bytes("short", b"data"),
            Err(EncryptedBackupError::WeakPassphrase)
        ));
        assert!(matches!(
            decrypt_bytes("long-enough-pass", b"HABITSBK"),
            Err(EncryptedBackupError::Format(_))
        ));
    }

    #[test]
    fn hostile_kdf_parameters_are_rejected_before_hashing() {
        let mut sealed = encrypt_bytes("passphrase-1", b"secret").unwrap();
        // m_cost = 0xFFFF_FFFF would try to allocate ~4 TiB.
        sealed[9..13].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            decrypt_bytes("passphrase-1", &sealed),
            Err(EncryptedBackupError::Format(_))
        ));
    }

    #[test]
    fn service_round_trip_restores_database() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("habits.sqlite");
        let db = SqliteDatabase::open(&db_path).unwrap();
        let repos = SqliteRepositories::new(db.clone());
        let habit = Habit::new(
            HabitName::new("Чтение").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        repos.habits.upsert(&habit).unwrap();

        let service = EncryptedBackupService::new(&db, dir.path().join("backups"));
        let target = dir.path().join("out").join("habits-test.hbk");
        let written = service
            .export_encrypted(&target, "strong passphrase")
            .unwrap();
        assert_eq!(written, target);
        assert!(target.exists());
        // The temporary plain snapshot must be removed.
        let leftovers: Vec<_> = fs::read_dir(dir.path().join("backups"))
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().contains("plain-export"))
            .collect();
        assert!(leftovers.is_empty());

        // Change the database after the backup.
        let mut changed = habit.clone();
        changed.name = HabitName::new("Прогулка").unwrap();
        repos.habits.upsert(&changed).unwrap();

        // Wrong passphrase leaves data untouched.
        assert!(matches!(
            service.restore_encrypted(&target, "wrong passphrase"),
            Err(EncryptedBackupError::Authentication)
        ));
        assert_eq!(
            repos.habits.find(habit.id).unwrap().unwrap().name.as_str(),
            "Прогулка"
        );

        let outcome = service
            .restore_encrypted(&target, "strong passphrase")
            .unwrap();
        assert_eq!(outcome.restored.id, "habits-test");
        assert!(outcome.safety_backup.is_some());
        assert_eq!(
            repos.habits.find(habit.id).unwrap().unwrap().name.as_str(),
            "Чтение"
        );
        assert_eq!(list_encrypted_backups(target.parent().unwrap()).len(), 1);
        // Temporary decrypted files are cleaned up.
        let leftovers: Vec<_> = fs::read_dir(dir.path().join("backups"))
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().contains("restore-enc"))
            .collect();
        assert!(leftovers.is_empty());
    }
}
