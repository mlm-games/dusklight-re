//! Save management over the memory-card storage the game uses.
//!
//! Port of the C++ save manager's file logic: storage resolution through
//! the Aurora card API (exact paths/names the game already uses), GCI and
//! raw-image payloads, `.dusksave` ZIP artifacts with mod sidecars, and
//! timestamped backups. Card discovery for snapshots goes through
//! `console-save-systems`; payload writes stay byte-exact with the game
//! (whole GCI files, Aurora raw insert/delete) so existing saves and
//! banners are preserved.

#[cfg(feature = "real-core")]
mod imp {
    use std::collections::{BTreeMap, BTreeSet};
    use std::ffi::CString;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    use console_save_systems::CardBackend as _;
    use console_save_systems::folder::FolderCard;
    use console_save_systems::raw::RawCard;
    use serde_json::{Value, json};

    use crate::core::{Core as _, LinkedCore};

    const GCI_HEADER_SIZE: usize = 0x40;
    const CARD_BLOCK_SIZE: usize = 0x2000;
    const MIN_RAW_SIZE: usize = 512 * 1024;
    const MAX_RAW_SIZE: usize = 16 * 1024 * 1024;
    const MAX_ARCHIVE_ENTRY_COUNT: usize = 130;
    const MAX_MOD_FILE_COUNT: usize = MAX_ARCHIVE_ENTRY_COUNT - 2;
    const MAX_METADATA_SIZE: usize = 1024 * 1024;
    const MAX_MOD_FILE_SIZE: usize = 1024 * 1024;
    const MAX_ARTIFACT_SIZE: usize = 160 * 1024 * 1024;
    const SAVE_FORMAT_VERSION: i64 = 1;
    const BACKUP_RETENTION: usize = 10;
    const APP_VERSION: &str = "0.0.0.0";

    const CARD_UNAVAILABLE: u32 = 0;
    const CARD_GCI_DIRECTORY: u32 = 1;
    const CARD_RAW_IMAGE: u32 = 2;

    unsafe extern "C" {
        fn aurora_card_get_type(channel: i32) -> u32;
        fn aurora_card_gci_filename(
            game: *const u8,
            maker: *const u8,
            file_name: *const u8,
            buffer: *mut u8,
            capacity: usize,
        ) -> usize;
        fn aurora_card_get_path(
            game_name: *const u8,
            card_type: u32,
            channel: i32,
            buffer: *mut u8,
            capacity: usize,
        ) -> usize;
        fn aurora_card_remount(channel: i32) -> bool;
        fn aurora_card_raw_list(
            image_path: *const u8,
            game: *const u8,
            maker: *const u8,
            visit: extern "C" fn(*const u8, *mut std::ffi::c_void),
            user_data: *mut std::ffi::c_void,
        ) -> bool;
        fn aurora_card_raw_extract(
            image_path: *const u8,
            game: *const u8,
            maker: *const u8,
            file_name: *const u8,
            gci_out: *mut u8,
            capacity: usize,
        ) -> usize;
        fn aurora_card_raw_insert(
            image_path: *const u8,
            gci: *const u8,
            size: usize,
            replace: bool,
        ) -> bool;
        fn aurora_card_raw_delete(
            image_path: *const u8,
            game: *const u8,
            maker: *const u8,
            file_name: *const u8,
        ) -> bool;
    }

    static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

    type Res<T> = Result<T, String>;

    fn ok<T>(value: T) -> Res<T> {
        Ok(value)
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum StorageKind {
        GciDirectory,
        RawImage,
    }

    #[derive(Clone, Debug)]
    struct Storage {
        kind: StorageKind,
        path: PathBuf,
        channel: i32,
        mounted: bool,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Identity {
        maker: String,
        game: String,
        save_name: String,
    }

    #[derive(Clone, Debug, Default)]
    struct GciHeader {
        maker: String,
        game: String,
        save_name: String,
        modified_time: u32,
        #[allow(dead_code)]
        block_count: u16,
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum ArtifactKind {
        Gci,
        Raw,
        DuskSave,
    }

    #[derive(Clone, Debug)]
    struct Artifact {
        kind: ArtifactKind,
        header: GciHeader,
        gci: Vec<u8>,
        raw: Vec<u8>,
        mod_files: BTreeMap<String, Vec<u8>>,
        declared_mods: Vec<(String, String)>,
    }

    impl Default for Artifact {
        fn default() -> Self {
            Self {
                kind: ArtifactKind::Gci,
                header: GciHeader::default(),
                gci: Vec::new(),
                raw: Vec::new(),
                mod_files: BTreeMap::new(),
                declared_mods: Vec::new(),
            }
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum ModDataAction {
        Replace,
        Clear,
        Keep,
    }

    fn cstr(text: &str) -> CString {
        CString::new(text).unwrap_or_default()
    }

    fn be_u16(bytes: &[u8]) -> u16 {
        u16::from_be_bytes([bytes[0], bytes[1]])
    }

    fn be_u32(bytes: &[u8]) -> u32 {
        u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    }

    fn fixed_string(bytes: &[u8]) -> String {
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        String::from_utf8_lossy(&bytes[..end]).into_owned()
    }

    fn is_valid_name(name: &str, max_bytes: usize) -> bool {
        !name.is_empty() && name.len() <= max_bytes && !name.contains('\0')
    }

    fn is_valid_save_name(name: &str) -> bool {
        is_valid_name(name, 31)
            && name != "."
            && name != ".."
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
    }

    fn is_valid_mod_id(id: &str) -> bool {
        is_valid_name(id, usize::MAX)
            && !id.starts_with('.')
            && !id.ends_with('.')
            && !id.contains("..")
            && id.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.')
    }

    fn is_safe_path_component(name: &str) -> bool {
        is_valid_name(name, usize::MAX)
            && name != "."
            && name != ".."
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
    }

    fn valid_raw(bytes: &[u8]) -> bool {
        if bytes.len() < MIN_RAW_SIZE
            || bytes.len() > MAX_RAW_SIZE
            || !bytes.len().is_power_of_two()
            || bytes.len() < 512
        {
            return false;
        }
        let mut checksum: u16 = 0;
        let mut inverse: u16 = 0;
        for i in 0..0xfe {
            let word = be_u16(&bytes[i * 2..]);
            checksum = checksum.wrapping_add(word);
            inverse = inverse.wrapping_add(word ^ 0xffff);
        }
        if checksum == 0xffff {
            checksum = 0;
        }
        if inverse == 0xffff {
            inverse = 0;
        }
        if checksum != be_u16(&bytes[0x1fc..]) || inverse != be_u16(&bytes[0x1fe..]) {
            return false;
        }
        let size_mb = be_u16(&bytes[0x22..]) as usize;
        (4..=128).contains(&size_mb)
            && size_mb.is_power_of_two()
            && size_mb * 16 * CARD_BLOCK_SIZE == bytes.len()
    }

    fn read_location(path: &Path, max_size: usize) -> Res<Vec<u8>> {
        let bytes = std::fs::read(path)
            .map_err(|e| format!("The selected file could not be opened. ({e})"))?;
        if bytes.len() > max_size {
            return Err("The selected file is too large.".to_string());
        }
        Ok(bytes)
    }

    fn write_bytes(path: &Path, bytes: &[u8]) -> Res<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Unable to open the destination file. ({e})"))?;
            }
        }
        std::fs::write(path, bytes)
            .map_err(|e| format!("Unable to open the destination file. ({e})"))
    }

    fn write_file_atomic(destination: &Path, bytes: &[u8]) -> Res<()> {
        let mut temporary = destination.as_os_str().to_owned();
        temporary.push(".tmp");
        let temporary = PathBuf::from(temporary);
        if let Err(error) = write_bytes(&temporary, bytes).and_then(|()| {
            #[cfg(windows)]
            let _ = std::fs::remove_file(destination);
            std::fs::rename(&temporary, destination)
                .map_err(|e| format!("The save could not be replaced: {e}"))
        }) {
            let _ = std::fs::remove_file(&temporary);
            return Err(error);
        }
        Ok(())
    }

    fn civil_from_days(mut z: i64) -> (i64, u32, u32) {
        z += 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = (z - era * 146_097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe as i64 + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        (if month <= 2 { y + 1 } else { y }, month, day)
    }

    fn utc_timestamp(filename: bool) -> String {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let days = secs.div_euclid(86_400);
        let day_secs = secs.rem_euclid(86_400);
        let (year, month, day) = civil_from_days(days);
        let hour = day_secs / 3_600;
        let minute = (day_secs % 3_600) / 60;
        let second = day_secs % 60;
        if filename {
            format!("{year:04}{month:02}{day:02}T{hour:02}{minute:02}{second:02}Z")
        } else {
            format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
        }
    }

    fn card_file_stem(maker: &str, game: &str, save_name: &str) -> String {
        let game_c = cstr(game);
        let maker_c = cstr(maker);
        let name_c = cstr(save_name);
        let mut buffer = [0u8; 64];
        let required = unsafe {
            aurora_card_gci_filename(
                game_c.as_ptr() as *const u8,
                maker_c.as_ptr() as *const u8,
                name_c.as_ptr() as *const u8,
                buffer.as_mut_ptr(),
                buffer.len(),
            )
        };
        if required == 0 || required > buffer.len() {
            return String::new();
        }
        let stem_len = required.saturating_sub(5);
        String::from_utf8_lossy(&buffer[..stem_len]).into_owned()
    }

    fn identity_for_disc(game_id: &str, save_name: &str) -> Option<Identity> {
        if game_id.len() != 6 || !is_valid_save_name(save_name) {
            return None;
        }
        Some(Identity {
            maker: game_id[4..].to_string(),
            game: game_id[..4].to_string(),
            save_name: save_name.to_string(),
        })
    }

    fn resolve_storage(game: &str, preferred: StorageKind) -> Res<Storage> {
        if game.len() != 4 {
            return Err("The memory card location could not be resolved.".to_string());
        }
        let channel = 0;
        let active_type = unsafe { aurora_card_get_type(channel) };
        let mut storage = Storage {
            kind: preferred,
            path: PathBuf::new(),
            channel,
            mounted: false,
        };
        if active_type != CARD_UNAVAILABLE {
            storage.kind = if active_type == CARD_GCI_DIRECTORY {
                StorageKind::GciDirectory
            } else {
                StorageKind::RawImage
            };
            storage.mounted = true;
        }
        let card_type = if storage.kind == StorageKind::GciDirectory {
            CARD_GCI_DIRECTORY
        } else {
            CARD_RAW_IMAGE
        };
        let game_c = cstr(game);
        let required = unsafe {
            aurora_card_get_path(
                game_c.as_ptr() as *const u8,
                card_type,
                channel,
                std::ptr::null_mut(),
                0,
            )
        };
        if required == 0 {
            return Err("The memory card location could not be resolved.".to_string());
        }
        let mut buffer = vec![0u8; required];
        let copied = unsafe {
            aurora_card_get_path(
                game_c.as_ptr() as *const u8,
                card_type,
                channel,
                buffer.as_mut_ptr(),
                buffer.len(),
            )
        };
        if copied != required {
            return Err("The memory card location could not be resolved.".to_string());
        }
        let text = String::from_utf8_lossy(&buffer[..required.saturating_sub(1)]).into_owned();
        storage.path = PathBuf::from(text);
        Ok(storage)
    }

    fn gci_path(storage: &Storage, identity: &Identity) -> PathBuf {
        storage.path.join(format!(
            "{}.gci",
            card_file_stem(&identity.maker, &identity.game, &identity.save_name)
        ))
    }

    fn backup_directory(storage: &Storage) -> PathBuf {
        let base = match storage.kind {
            StorageKind::GciDirectory => storage.path.clone(),
            StorageKind::RawImage => storage
                .path
                .parent()
                .map(|parent| parent.to_path_buf())
                .unwrap_or_default(),
        };
        base.join("backups")
    }

    fn save_sidecar_directory(
        storage: &Storage,
        identity: &Identity,
    ) -> PathBuf {
        let stem = card_file_stem(&identity.maker, &identity.game, &identity.save_name);
        match storage.kind {
            StorageKind::GciDirectory => storage.path.join(format!("{stem}.mods")),
            StorageKind::RawImage => {
                let mut root = storage.path.clone().into_os_string();
                root.push(".mods");
                PathBuf::from(root).join(stem)
            }
        }
    }

    fn parse_gci(bytes: &[u8]) -> Res<GciHeader> {
        if bytes.len() < GCI_HEADER_SIZE
            || (bytes.len() - GCI_HEADER_SIZE) % CARD_BLOCK_SIZE != 0
        {
            return Err("The selected file is not a valid GCI save.".to_string());
        }
        let block_count = be_u16(&bytes[0x38..]);
        if block_count == 0
            || block_count as usize != (bytes.len() - GCI_HEADER_SIZE) / CARD_BLOCK_SIZE
        {
            return Err("The selected file has an invalid GCI header.".to_string());
        }
        let save_name = fixed_string(&bytes[8..40]);
        let game = fixed_string(&bytes[0..4]);
        let maker = fixed_string(&bytes[4..6]);
        if save_name.is_empty() || game.len() != 4 || maker.len() != 2 {
            return Err("The selected file has an invalid GCI filename.".to_string());
        }
        Ok(GciHeader {
            maker,
            game,
            save_name,
            modified_time: be_u32(&bytes[0x28..]),
            block_count,
        })
    }

    fn disc_compatible(header: &GciHeader, identity: &Identity) -> bool {
        if header.game.len() != 4 || header.maker.len() != 2 || header.maker != identity.maker {
            return false;
        }
        if header.game == identity.game {
            return true;
        }
        let header_prefix = &header.game.as_bytes()[..3];
        let identity_prefix = &identity.game.as_bytes()[..3];
        header_prefix == identity_prefix
            || (header_prefix == b"RZD" && identity_prefix == b"GZ2")
            || (header_prefix == b"GZ2" && identity_prefix == b"RZD")
    }

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = !0u32;
        for &byte in bytes {
            crc ^= byte as u32;
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB88320 & mask);
            }
        }
        !crc
    }

    fn zip_write(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        let mut central: Vec<u8> = Vec::new();
        for (name, data) in entries {
            let crc = crc32(data);
            let offset = out.len() as u32;
            let size = data.len() as u32;
            out.extend_from_slice(&0x04034b50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0x0800u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0x21u16.to_le_bytes());
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);

            central.extend_from_slice(&0x02014b50u32.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0x0800u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0x21u16.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let central_offset = out.len() as u32;
        let central_size = central.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(&0x06054b50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&central_size.to_le_bytes());
        out.extend_from_slice(&central_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    struct ZipEntryData {
        name: String,
        method: u16,
        data: Vec<u8>,
    }

    fn zip_read(bytes: &[u8]) -> Res<Vec<ZipEntryData>> {
        let find_eocd = |bytes: &[u8]| -> Option<usize> {
            if bytes.len() < 22 {
                return None;
            }
            let start = bytes.len().saturating_sub(22 + 65536);
            (start..=bytes.len() - 22)
                .rev()
                .find(|&i| &bytes[i..i + 4] == b"PK\x05\x06")
        };
        let Some(eocd) = find_eocd(bytes) else {
            return Err("The selected ZIP is not a Dusklight save.".to_string());
        };
        let entry_count = u16::from_le_bytes([bytes[eocd + 10], bytes[eocd + 11]]) as usize;
        let central_offset = u32::from_le_bytes([
            bytes[eocd + 16],
            bytes[eocd + 17],
            bytes[eocd + 18],
            bytes[eocd + 19],
        ]) as usize;
        let mut entries = Vec::new();
        let mut cursor = central_offset;
        for _ in 0..entry_count {
            if cursor + 46 > bytes.len() || &bytes[cursor..cursor + 4] != b"PK\x01\x02" {
                return Err("The selected ZIP is not a Dusklight save.".to_string());
            }
            let method = u16::from_le_bytes([bytes[cursor + 10], bytes[cursor + 11]]);
            let comp_size = u32::from_le_bytes([
                bytes[cursor + 20],
                bytes[cursor + 21],
                bytes[cursor + 22],
                bytes[cursor + 23],
            ]) as usize;
            let uncomp_size = u32::from_le_bytes([
                bytes[cursor + 24],
                bytes[cursor + 25],
                bytes[cursor + 26],
                bytes[cursor + 27],
            ]) as usize;
            let name_len = u16::from_le_bytes([bytes[cursor + 28], bytes[cursor + 29]]) as usize;
            let extra_len = u16::from_le_bytes([bytes[cursor + 30], bytes[cursor + 31]]) as usize;
            let comment_len =
                u16::from_le_bytes([bytes[cursor + 32], bytes[cursor + 33]]) as usize;
            let local_offset = u32::from_le_bytes([
                bytes[cursor + 42],
                bytes[cursor + 43],
                bytes[cursor + 44],
                bytes[cursor + 45],
            ]) as usize;
            let name_start = cursor + 46;
            if name_start + name_len > bytes.len() {
                return Err("The selected ZIP is not a Dusklight save.".to_string());
            }
            let name = String::from_utf8_lossy(&bytes[name_start..name_start + name_len])
                .into_owned();
            cursor = name_start + name_len + extra_len + comment_len;

            if local_offset + 30 > bytes.len() || &bytes[local_offset..local_offset + 4] != b"PK\x03\x04" {
                return Err("The selected ZIP is not a Dusklight save.".to_string());
            }
            let local_name_len =
                u16::from_le_bytes([bytes[local_offset + 26], bytes[local_offset + 27]]) as usize;
            let local_extra_len =
                u16::from_le_bytes([bytes[local_offset + 28], bytes[local_offset + 29]]) as usize;
            let data_start = local_offset + 30 + local_name_len + local_extra_len;
            if data_start + comp_size > bytes.len() {
                return Err("The selected ZIP is not a Dusklight save.".to_string());
            }
            if uncomp_size > MAX_RAW_SIZE + GCI_HEADER_SIZE {
                return Err("The save archive contains an invalid or oversized entry.".to_string());
            }
            let compressed = &bytes[data_start..data_start + comp_size];
            let data = match method {
                0 => compressed.to_vec(),
                8 => miniz_oxide::inflate::decompress_to_vec(compressed)
                    .map_err(|_| "The save archive could not be read.".to_string())?,
                _ => return Err("The save archive could not be read.".to_string()),
            };
            if data.len() != uncomp_size {
                return Err("The save archive could not be read.".to_string());
            }
            let expected_crc = u32::from_le_bytes([
                bytes[cursor + 16],
                bytes[cursor + 17],
                bytes[cursor + 18],
                bytes[cursor + 19],
            ]);
            if crc32(&data) != expected_crc {
                return Err("The save archive could not be read.".to_string());
            }
            entries.push(ZipEntryData {
                name,
                method,
                data,
            });
        }
        Ok(entries)
    }

    fn mod_version(id: &str) -> String {
        let id_c = cstr(id);
        let mut buf = vec![0u8; 4096];
        let written = unsafe {
            crate::bridge::ffi::dusk_mod_version(id_c.as_ptr() as *const u8, buf.as_mut_ptr(), 4096)
        } as usize;
        buf.truncate(written.min(buf.len()));
        String::from_utf8_lossy(&buf).into_owned()
    }

    fn pack_dusksave(gci: &[u8], mod_files: &BTreeMap<String, Vec<u8>>) -> Res<Vec<u8>> {
        parse_gci(gci)?;
        let mods: Vec<Value> = mod_files
            .keys()
            .map(|id| json!({"id": id, "version": mod_version(id)}))
            .collect();
        let metadata = json!({
            "version": SAVE_FORMAT_VERSION,
            "dusklight": APP_VERSION,
            "created": utc_timestamp(false),
            "mods": mods,
        });
        let mut entries = vec![
            ("save.json".to_string(), metadata.to_string().into_bytes()),
            ("save.gci".to_string(), gci.to_vec()),
        ];
        for (id, data) in mod_files {
            entries.push((format!("mods/{id}.json"), data.clone()));
        }
        Ok(zip_write(&entries))
    }

    fn read_dusksave(bytes: Vec<u8>) -> Res<Artifact> {
        let entries = zip_read(&bytes)?;
        if entries.len() > MAX_ARCHIVE_ENTRY_COUNT {
            return Err("The save archive contains too many entries.".to_string());
        }
        let mut metadata_index: Option<usize> = None;
        let mut gci_index: Option<usize> = None;
        let mut metadata_count = 0;
        let mut gci_count = 0;
        for (index, entry) in entries.iter().enumerate() {
            if entry.name.ends_with('/') {
                continue;
            }
            if entry.name == "save.json" {
                metadata_index = Some(index);
                metadata_count += 1;
            } else if entry.name == "save.gci" {
                gci_index = Some(index);
                gci_count += 1;
            }
        }
        if metadata_count != 1 || gci_count != 1 {
            return Err("The selected ZIP is not a Dusklight save.".to_string());
        }
        let metadata_entry = &entries[metadata_index.unwrap()];
        let gci_entry = &entries[gci_index.unwrap()];
        if metadata_entry.data.len() > MAX_METADATA_SIZE
            || gci_entry.data.len() > MAX_RAW_SIZE + GCI_HEADER_SIZE
        {
            return Err("The save archive contains an invalid or oversized entry.".to_string());
        }
        let header = parse_gci(&gci_entry.data)?;
        let mut artifact = Artifact {
            kind: ArtifactKind::DuskSave,
            header,
            gci: gci_entry.data.clone(),
            ..Artifact::default()
        };
        let metadata: Value = serde_json::from_slice(&metadata_entry.data)
            .map_err(|_| "The Dusklight save metadata is invalid.".to_string())?;
        let valid_metadata = metadata.is_object()
            && metadata.get("version").and_then(|v| v.as_i64()) == Some(SAVE_FORMAT_VERSION)
            && metadata.get("dusklight").is_some_and(|v| v.is_string())
            && metadata.get("created").is_some_and(|v| v.is_string())
            && metadata.get("mods").is_some_and(|v| v.is_array());
        if !valid_metadata {
            return Err("The Dusklight save uses an unsupported format version.".to_string());
        }
        let mut declared_ids = BTreeSet::new();
        for module in metadata["mods"].as_array().unwrap() {
            let id = module.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let version = module.get("version").and_then(|v| v.as_str());
            if !module.is_object()
                || !is_valid_mod_id(id)
                || !declared_ids.insert(id.to_string())
                || version.is_none()
            {
                return Err("The Dusklight save metadata is invalid.".to_string());
            }
            artifact
                .declared_mods
                .push((id.to_string(), version.unwrap().to_string()));
        }
        for entry in &entries {
            if entry.name.ends_with('/') {
                continue;
            }
            let Some(child) = entry.name.strip_prefix("mods/") else {
                continue;
            };
            if !is_safe_path_component(child) || !child.ends_with(".json") {
                return Err("The save archive contains an unsafe mod data path.".to_string());
            }
            let id = &child[..child.len() - 5];
            if !is_valid_mod_id(id) || artifact.mod_files.contains_key(id) {
                return Err("The save archive contains an invalid mod data entry.".to_string());
            }
            if entry.data.len() > MAX_MOD_FILE_SIZE {
                return Err("The save archive contains an invalid or oversized entry.".to_string());
            }
            artifact.mod_files.insert(id.to_string(), entry.data.clone());
        }
        if artifact.mod_files.len() != artifact.declared_mods.len()
            || artifact
                .declared_mods
                .iter()
                .any(|(id, _)| !artifact.mod_files.contains_key(id))
        {
            return Err("The save archive metadata does not match its mod data.".to_string());
        }
        Ok(artifact)
    }

    fn read_artifact(path: &Path) -> Res<Artifact> {
        let bytes = read_location(path, MAX_ARTIFACT_SIZE)?;
        if bytes.len() >= 4 && &bytes[0..4] == b"PK\x03\x04" {
            return read_dusksave(bytes);
        }
        if let Ok(header) = parse_gci(&bytes) {
            return Ok(Artifact {
                kind: ArtifactKind::Gci,
                header,
                gci: bytes,
                ..Artifact::default()
            });
        }
        if valid_raw(&bytes) {
            return Ok(Artifact {
                kind: ArtifactKind::Raw,
                raw: bytes,
                ..Artifact::default()
            });
        }
        Err("The selected file is not a GCI, raw card image, or Dusklight save.".to_string())
    }

    fn read_current_gci(storage: &Storage, identity: &Identity) -> Res<Option<Vec<u8>>> {
        if storage.kind == StorageKind::RawImage {
            let image = cstr(&storage.path.to_string_lossy());
            let game = cstr(&identity.game);
            let maker = cstr(&identity.maker);
            let name = cstr(&identity.save_name);
            let required = unsafe {
                aurora_card_raw_extract(
                    image.as_ptr() as *const u8,
                    game.as_ptr() as *const u8,
                    maker.as_ptr() as *const u8,
                    name.as_ptr() as *const u8,
                    std::ptr::null_mut(),
                    0,
                )
            };
            if required == 0 {
                return Ok(None);
            }
            let mut gci = vec![0u8; required];
            let copied = unsafe {
                aurora_card_raw_extract(
                    image.as_ptr() as *const u8,
                    game.as_ptr() as *const u8,
                    maker.as_ptr() as *const u8,
                    name.as_ptr() as *const u8,
                    gci.as_mut_ptr(),
                    gci.len(),
                )
            };
            if copied != required {
                return Err("The save could not be extracted from the card image.".to_string());
            }
            return Ok(Some(gci));
        }

        if !storage.path.exists() {
            if storage.path.symlink_metadata().is_err() {
                return Ok(None);
            }
            return Err("Unable to inspect the save folder.".to_string());
        }
        let canonical = gci_path(storage, identity);
        let canonical_name = canonical.file_name().map(|n| n.to_owned());
        let entries = std::fs::read_dir(&storage.path)
            .map_err(|e| format!("Unable to inspect the save folder: {e}"))?;
        for entry in entries.flatten() {
            if Some(entry.file_name()) != canonical_name {
                continue;
            }
            if !entry.path().is_file() {
                return Err("The expected save path is not a regular file.".to_string());
            }
            let bytes = read_location(&entry.path(), MAX_RAW_SIZE + GCI_HEADER_SIZE)?;
            let header = parse_gci(&bytes)?;
            if header.game != identity.game
                || header.maker != identity.maker
                || header.save_name != identity.save_name
            {
                return Err("The save filename does not match the save data it contains.".to_string());
            }
            return Ok(Some(bytes));
        }
        if canonical.symlink_metadata().is_ok() {
            return Err("The expected save path is occupied. Check its filename and letter case.".to_string());
        }
        Ok(None)
    }

    fn read_mod_files(
        storage: &Storage,
        identity: &Identity,
    ) -> Res<BTreeMap<String, Vec<u8>>> {
        let directory = save_sidecar_directory(storage, identity);
        let mut files = BTreeMap::new();
        if !directory.exists() {
            return Ok(files);
        }
        let entries = std::fs::read_dir(&directory)
            .map_err(|e| format!("Unable to inspect mod save data: {e}"))?;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let id = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !is_valid_mod_id(&id) {
                continue;
            }
            let data = read_location(&path, MAX_MOD_FILE_SIZE)?;
            files.insert(id, data);
            if files.len() > MAX_MOD_FILE_COUNT {
                return Err("There are too many mod save data files to archive.".to_string());
            }
        }
        Ok(files)
    }

    fn backup_save_name(name: &str, game: &str, maker: &str) -> Option<String> {
        let prefix = card_file_stem(maker, game, "");
        let mut rest = name.strip_prefix(&prefix)?;
        rest = rest.strip_suffix(".dusksave")?;
        let digits = |value: &str| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit());
        if !rest.ends_with('Z') {
            let separator = rest.rfind('-')?;
            if !digits(&rest[separator + 1..]) {
                return None;
            }
            rest = &rest[..separator];
        }
        if rest.len() < 18 {
            return None;
        }
        let timestamp = &rest[rest.len() - 16..];
        if rest.as_bytes()[rest.len() - 17] != b'-'
            || timestamp.as_bytes()[8] != b'T'
            || timestamp.as_bytes()[15] != b'Z'
            || !digits(&timestamp[..8])
            || !digits(&timestamp[9..15])
        {
            return None;
        }
        let save_name = &rest[..rest.len() - 17];
        is_valid_save_name(save_name).then(|| save_name.to_string())
    }

    extern "C" fn collect_raw_name(name: *const u8, user_data: *mut std::ffi::c_void) {
        if name.is_null() || user_data.is_null() {
            return;
        }
        let text = unsafe { std::ffi::CStr::from_ptr(name as *const std::ffi::c_char) };
        let names = unsafe { &mut *(user_data as *mut BTreeSet<String>) };
        names.insert(text.to_string_lossy().into_owned());
    }

    fn discover_raw_names(storage: &Storage, game: &str, maker: &str) -> Res<BTreeSet<String>> {
        // Primary discovery through console-save-systems' raw-image reader;
        // fall back to the Aurora raw list (the game's own reader) when the
        // image cannot be parsed that way.
        if let Ok(card) = RawCard::open(&storage.path) {
            if let Ok(saves) = card.saves() {
                return Ok(saves
                    .into_iter()
                    .filter(|save| {
                        String::from_utf8_lossy(&save.game_code).trim_end_matches('\0') == game
                            && String::from_utf8_lossy(&save.maker_code).trim_end_matches('\0')
                                == maker
                    })
                    .map(|save| save.file_name)
                    .collect());
            }
        }
        let mut names = BTreeSet::new();
        let image = cstr(&storage.path.to_string_lossy());
        let game_c = cstr(game);
        let maker_c = cstr(maker);
        let listed = unsafe {
            aurora_card_raw_list(
                image.as_ptr() as *const u8,
                game_c.as_ptr() as *const u8,
                maker_c.as_ptr() as *const u8,
                collect_raw_name,
                &mut names as *mut BTreeSet<String> as *mut std::ffi::c_void,
            )
        };
        if !listed {
            return Err("The memory card image could not be read.".to_string());
        }
        Ok(names)
    }

    fn discover_gci_names(storage: &Storage, game: &str, maker: &str) -> BTreeSet<String> {
        let mut game_bytes = [0u8; 4];
        let mut maker_bytes = [0u8; 2];
        game_bytes.copy_from_slice(&game.as_bytes()[..4.min(game.len())]);
        maker_bytes.copy_from_slice(&maker.as_bytes()[..2.min(maker.len())]);
        let mut names = BTreeSet::new();
        if let Ok(card) = FolderCard::open(&storage.path) {
            if let Ok(saves) = card.saves() {
                for save in saves {
                    if save.game_code == game_bytes && save.maker_code == maker_bytes {
                        names.insert(save.file_name);
                    }
                }
            }
        }
        // Filesystem scan mirroring the game-side manager: canonical
        // filenames only, header must match. Unioned with the FolderCard
        // discovery above; list_card_saves validates every candidate.
        if let Ok(entries) = std::fs::read_dir(&storage.path) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() || path.extension().is_none_or(|ext| ext != "gci") {
                    continue;
                }
                let Ok(bytes) = read_location(&path, MAX_RAW_SIZE + GCI_HEADER_SIZE) else {
                    continue;
                };
                let Ok(header) = parse_gci(&bytes) else {
                    continue;
                };
                if header.game == game
                    && header.maker == maker
                    && entry.file_name().to_string_lossy()
                        == format!(
                            "{}.gci",
                            card_file_stem(maker, game, &header.save_name)
                        )
                {
                    names.insert(header.save_name);
                }
            }
        }
        names
    }

    fn list_card_saves(storage: &Storage, game: &str, maker: &str) -> Res<Vec<Identity>> {
        let mut names = BTreeSet::new();
        if storage.path.exists() {
            match storage.kind {
                StorageKind::RawImage => {
                    names = discover_raw_names(storage, game, maker)?;
                }
                StorageKind::GciDirectory => {
                    names = discover_gci_names(storage, game, maker);
                }
            }
        }
        let mut identities = Vec::new();
        for name in names {
            if !is_valid_save_name(&name) {
                continue;
            }
            let identity = Identity {
                maker: maker.to_string(),
                game: game.to_string(),
                save_name: name,
            };
            // Validate exactly like the game-side manager: the payload must
            // parse and its header must match the requested identity.
            match read_current_gci(storage, &identity) {
                Ok(Some(bytes)) => {
                    if let Ok(header) = parse_gci(&bytes) {
                        if header.game == identity.game
                            && header.maker == identity.maker
                            && header.save_name == identity.save_name
                        {
                            identities.push(identity);
                        }
                    }
                }
                Ok(None) => {}
                Err(_) => {}
            }
        }
        Ok(identities)
    }

    fn list_saves(storage: &Storage, game: &str, maker: &str) -> Res<Vec<Identity>> {
        let mut saves = list_card_saves(storage, game, maker)?;
        let mut names: BTreeSet<String> = saves.iter().map(|s| s.save_name.clone()).collect();
        let mut add_name = |name: &str, saves: &mut Vec<Identity>| {
            if is_valid_save_name(name) && names.insert(name.to_string()) {
                saves.push(Identity {
                    maker: maker.to_string(),
                    game: game.to_string(),
                    save_name: name.to_string(),
                });
            }
        };
        let prefix = card_file_stem(maker, game, "");
        let gci_directory = storage.kind == StorageKind::GciDirectory;
        let mut mod_root = storage.path.clone();
        if !gci_directory {
            let mut root = mod_root.into_os_string();
            root.push(".mods");
            mod_root = PathBuf::from(root);
        }
        if mod_root.exists() {
            if let Ok(entries) = std::fs::read_dir(&mod_root) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if !entry.path().is_dir()
                        || !name.starts_with(&prefix)
                        || (gci_directory && !name.ends_with(".mods"))
                    {
                        continue;
                    }
                    let end = name.len() - prefix.len() - if gci_directory { 5 } else { 0 };
                    let save_name = &name[prefix.len()..end];
                    if !is_valid_save_name(save_name) {
                        continue;
                    }
                    if let Ok(mod_entries) = std::fs::read_dir(entry.path()) {
                        for module in mod_entries.flatten() {
                            let module_path = module.path();
                            let stem = module_path
                                .file_stem()
                                .map(|stem| stem.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            if module_path.is_file()
                                && module_path.extension().is_none_or(|ext| ext != "json")
                                == false
                                && is_valid_mod_id(&stem)
                            {
                                add_name(save_name, &mut saves);
                                break;
                            }
                        }
                    }
                }
            }
        }
        let backups = backup_directory(storage);
        if backups.exists() {
            if let Ok(entries) = std::fs::read_dir(&backups) {
                for entry in entries.flatten() {
                    if entry.path().is_file() {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        if let Some(save_name) = backup_save_name(&name, game, maker) {
                            add_name(&save_name, &mut saves);
                        }
                    }
                }
            }
        }
        saves.sort_by(|a, b| a.save_name.cmp(&b.save_name));
        Ok(saves)
    }

    struct SaveInspect {
        present: bool,
        size: u64,
        modified: u32,
        mods: Vec<(String, String, usize)>,
    }

    fn inspect_save(storage: &Storage, identity: &Identity) -> Res<SaveInspect> {
        let mut info = SaveInspect {
            present: false,
            size: 0,
            modified: 0,
            mods: Vec::new(),
        };
        if let Some(bytes) = read_current_gci(storage, identity)? {
            let header = parse_gci(&bytes)?;
            info.present = true;
            info.size = bytes.len() as u64;
            info.modified = header.modified_time;
        }
        for (id, data) in read_mod_files(storage, identity)? {
            info.mods.push((id.clone(), mod_version(&id), data.len()));
        }
        Ok(info)
    }

    fn ensure_write_allowed(storage: &Storage) -> Res<()> {
        if storage.mounted && !unsafe { crate::bridge::ffi::dusk_saves_card_idle() } {
            return Err("The memory card is busy. Try again after returning to the main menu.".to_string());
        }
        Ok(())
    }

    fn finish_write(storage: &Storage, identities: &[Identity]) -> Res<()> {
        let remounted = !storage.mounted || unsafe { aurora_card_remount(storage.channel) };
        for identity in identities {
            let name = cstr(&identity.save_name);
            unsafe { crate::bridge::ffi::dusk_saves_invalidate_save(name.as_ptr() as *const u8) };
        }
        if !remounted {
            return Err("The save changed on disk, but the memory card could not be remounted.".to_string());
        }
        Ok(())
    }

    fn write_gci(storage: &Storage, identity: &Identity, gci: &[u8]) -> Res<()> {
        if storage.kind == StorageKind::RawImage {
            let image = cstr(&storage.path.to_string_lossy());
            let inserted = unsafe {
                aurora_card_raw_insert(image.as_ptr() as *const u8, gci.as_ptr(), gci.len(), true)
            };
            if !inserted {
                return Err("The save could not be written to the card image.".to_string());
            }
            return Ok(());
        }
        write_file_atomic(&gci_path(storage, identity), gci)
    }

    fn replace_sidecars(
        storage: &Storage,
        identity: &Identity,
        files: &BTreeMap<String, Vec<u8>>,
    ) -> Res<()> {
        let destination = save_sidecar_directory(storage, identity);
        let suffix = format!(".replace-{}", TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed));
        let mut staging_os = destination.clone().into_os_string();
        staging_os.push(&suffix);
        let staging = PathBuf::from(staging_os);
        let mut previous_os = destination.clone().into_os_string();
        previous_os.push(format!("{suffix}.old"));
        let previous = PathBuf::from(previous_os);
        let _ = std::fs::remove_dir_all(&staging);
        let _ = std::fs::remove_dir_all(&previous);
        let result = (|| -> Res<()> {
            if !files.is_empty() {
                std::fs::create_dir_all(&staging)
                    .map_err(|e| format!("Unable to replace mod save data: {e}"))?;
                for (id, data) in files {
                    write_bytes(&staging.join(format!("{id}.json")), data)
                        .map_err(|e| format!("Unable to stage mod save data: {e}"))?;
                }
            }
            if destination.exists() {
                std::fs::rename(&destination, &previous)
                    .map_err(|e| format!("Unable to replace mod save data: {e}"))?;
            }
            if !files.is_empty() {
                if let Err(error) = std::fs::rename(&staging, &destination) {
                    if previous.exists() {
                        let _ = std::fs::rename(&previous, &destination);
                    }
                    return Err(format!("Unable to replace mod save data: {error}"));
                }
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_dir_all(&staging);
        }
        let _ = std::fs::remove_dir_all(&previous);
        result
    }

    fn list_backups(storage: &Storage, identity: &Identity) -> Res<Vec<(PathBuf, String, u64)>> {
        let directory = backup_directory(storage);
        let mut backups = Vec::new();
        if !directory.exists() {
            return Ok(backups);
        }
        let entries = std::fs::read_dir(&directory)
            .map_err(|e| format!("Unable to inspect backups: {e}"))?;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if backup_save_name(&name, &identity.game, &identity.maker).as_deref()
                != Some(identity.save_name.as_str())
            {
                continue;
            }
            let path = entry.path();
            if path.is_file() {
                let modified = path
                    .metadata()
                    .and_then(|meta| meta.modified())
                    .ok()
                    .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|duration| duration.as_secs())
                    .unwrap_or(0);
                backups.push((path, name, modified));
            }
        }
        backups.sort_by(|a, b| b.2.cmp(&a.2));
        Ok(backups)
    }

    fn backup_existing_save(storage: &Storage, identity: &Identity) -> Res<Option<PathBuf>> {
        let Some(current) = read_current_gci(storage, identity)? else {
            return Ok(None);
        };
        let mod_files = read_mod_files(storage, identity)?;
        let directory = backup_directory(storage);
        std::fs::create_dir_all(&directory)
            .map_err(|e| format!("Backup failed: {e}"))?;
        let prefix = format!(
            "{}-{}",
            card_file_stem(&identity.maker, &identity.game, &identity.save_name),
            utc_timestamp(true)
        );
        let mut destination = directory.join(format!("{prefix}.dusksave"));
        let mut suffix = 1;
        while destination.exists() {
            destination = directory.join(format!("{prefix}-{suffix}.dusksave"));
            suffix += 1;
        }
        let packed = pack_dusksave(&current, &mod_files)
            .map_err(|message| format!("Backup failed: {message}"))?;
        let mut temporary_os = destination.clone().into_os_string();
        temporary_os.push(".tmp");
        let temporary = PathBuf::from(temporary_os);
        write_bytes(&temporary, &packed).map_err(|e| format!("Backup failed: {e}"))?;
        std::fs::rename(&temporary, &destination)
            .map_err(|e| format!("Backup failed: {e}"))?;
        if let Ok(backups) = list_backups(storage, identity) {
            let mut retained = 1usize;
            for (path, _, _) in &backups {
                if *path != destination {
                    if retained >= BACKUP_RETENTION {
                        let _ = std::fs::remove_file(path);
                    }
                    retained += 1;
                }
            }
        }
        Ok(Some(destination))
    }

    fn apply_artifact(
        storage: &Storage,
        identity: &Identity,
        artifact: &Artifact,
        mod_action: ModDataAction,
        backup_current: bool,
    ) -> Res<()> {
        ensure_write_allowed(storage)?;
        if artifact.kind == ArtifactKind::Raw {
            return Err("The selected artifact is not an individual save.".to_string());
        }
        let header = parse_gci(&artifact.gci)?;
        if !disc_compatible(&header, identity) {
            return Err(format!(
                "This save is for {}-{}, but the configured disc uses {}-{}.",
                header.maker, header.game, identity.maker, identity.game
            ));
        }
        if !is_valid_save_name(&header.save_name) || header.save_name != identity.save_name {
            return Err("The imported save name does not match its destination.".to_string());
        }
        if backup_current {
            backup_existing_save(storage, identity)?;
        }
        let mut gci = artifact.gci.clone();
        gci[0..4].copy_from_slice(&identity.game.as_bytes()[..4]);
        write_gci(storage, identity, &gci)?;
        let effective_action = if artifact.kind == ArtifactKind::DuskSave {
            ModDataAction::Replace
        } else {
            mod_action
        };
        if effective_action != ModDataAction::Keep {
            let empty = BTreeMap::new();
            let files = if effective_action == ModDataAction::Replace {
                &artifact.mod_files
            } else {
                &empty
            };
            if let Err(error) = replace_sidecars(storage, identity, files) {
                let _ = finish_write(storage, std::slice::from_ref(identity));
                return Err(error);
            }
        }
        finish_write(storage, std::slice::from_ref(identity))
    }

    fn delete_save(storage: &Storage, identity: &Identity) -> Res<()> {
        ensure_write_allowed(storage)?;
        let Some(_current) = read_current_gci(storage, identity)? else {
            return Err("There is no save file to delete.".to_string());
        };
        backup_existing_save(storage, identity)?;
        if storage.kind == StorageKind::RawImage {
            let image = cstr(&storage.path.to_string_lossy());
            let game = cstr(&identity.game);
            let maker = cstr(&identity.maker);
            let name = cstr(&identity.save_name);
            let deleted = unsafe {
                aurora_card_raw_delete(
                    image.as_ptr() as *const u8,
                    game.as_ptr() as *const u8,
                    maker.as_ptr() as *const u8,
                    name.as_ptr() as *const u8,
                )
            };
            if !deleted {
                return Err("The save could not be deleted from the card image.".to_string());
            }
        } else {
            let path = gci_path(storage, identity);
            if !path.exists() {
                return Err("The save file could not be deleted.".to_string());
            }
            std::fs::remove_file(&path)
                .map_err(|e| format!("The save could not be deleted: {e}"))?;
        }
        if let Err(error) = replace_sidecars(storage, identity, &BTreeMap::new()) {
            let _ = finish_write(storage, std::slice::from_ref(identity));
            return Err(error);
        }
        finish_write(storage, std::slice::from_ref(identity))
    }

    fn result_json(outcome: &Res<()>) -> Value {
        match outcome {
            Ok(()) => json!({"ok": true, "message": ""}),
            Err(message) => json!({"ok": false, "message": message}),
        }
    }

    fn result_json_message(outcome: &Res<String>) -> Value {
        match outcome {
            Ok(message) => json!({"ok": true, "message": message}),
            Err(message) => json!({"ok": false, "message": message}),
        }
    }

    fn preferred_kind(core: &LinkedCore) -> StorageKind {
        let card_type = core
            .settings_snapshot()
            .and_then(|settings| {
                settings
                    .get("backend.cardFileType")
                    .and_then(|value| value.as_i64())
            })
            .unwrap_or(0);
        if card_type == 0 {
            StorageKind::RawImage
        } else {
            StorageKind::GciDirectory
        }
    }

    struct SaveContext {
        storage: Storage,
        identity: Identity,
    }

    fn save_context(core: &LinkedCore, save_name: &str) -> Res<SaveContext> {
        let info = core.prelaunch_info().unwrap_or(Value::Null);
        let restart_pending = info.get("restartPending").and_then(|v| v.as_bool()).unwrap_or(false);
        let configured = info.get("configuredDiscPath").and_then(|v| v.as_str()).unwrap_or("");
        let active = info.get("activeDiscPath").and_then(|v| v.as_str()).unwrap_or("");
        if restart_pending || (!active.is_empty() && configured != active) {
            return Err("Restart required before managing saves.".to_string());
        }
        let can_launch = info
            .get("configuredDiscCanLaunch")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let game_id = info.get("discGameId").and_then(|v| v.as_str()).unwrap_or("");
        let Some(identity) = identity_for_disc(game_id, save_name) else {
            return Err("A disc must be configured before managing saves.".to_string());
        };
        if !can_launch {
            return Err("A disc must be configured before managing saves.".to_string());
        }
        let storage = resolve_storage(&identity.game, preferred_kind(core))?;
        Ok(SaveContext { storage, identity })
    }

    pub fn snapshot(core: &LinkedCore) -> Option<Value> {
        let info = core.prelaunch_info()?;
        let modes = info.get("modes").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let game_id = info.get("discGameId").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let needs_disc = info
            .get("configuredDiscPath")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .is_empty();
        let restart_pending = info.get("restartPending").and_then(|v| v.as_bool()).unwrap_or(false);
        let preferred = preferred_kind(core);
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut saves = Vec::new();
        for mode in &modes {
            let Some(save_name) = mode.get("saveName").and_then(|v| v.as_str()) else {
                continue;
            };
            if !seen.insert(save_name.to_string()) {
                continue;
            }
            let label = mode.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let mut entry = json!({
                "saveName": save_name,
                "label": label,
                "present": false,
                "size": 0,
                "modified": 0,
                "mods": [],
            });
            if !needs_disc {
                if let Some(identity) = identity_for_disc(&game_id, save_name) {
                    if let Ok(storage) = resolve_storage(&identity.game, preferred) {
                        if let Ok(inspect) = inspect_save(&storage, &identity) {
                            entry["present"] = json!(inspect.present);
                            entry["size"] = json!(inspect.size);
                            entry["modified"] = json!(inspect.modified);
                            entry["mods"] = Value::Array(
                                inspect
                                    .mods
                                    .iter()
                                    .map(|(id, version, size)| {
                                        json!({"id": id, "version": version, "size": size})
                                    })
                                    .collect(),
                            );
                            if let Ok(backups) = list_backups(&storage, &identity) {
                                entry["backupCount"] = json!(backups.len());
                            }
                        }
                    }
                }
            }
            saves.push(entry);
        }
        Some(json!({
            "needsDisc": needs_disc,
            "restartPending": restart_pending,
            "saves": saves,
        }))
    }

    pub fn delete(core: &LinkedCore, name: &str) -> Option<Value> {
        let outcome = save_context(core, name)
            .and_then(|context| delete_save(&context.storage, &context.identity));
        Some(result_json(&outcome))
    }

    pub fn export(core: &LinkedCore, name: &str, include_mods: bool, dest: &str) -> Option<Value> {
        let outcome: Res<String> = (|| {
            let context = save_context(core, name)?;
            let Some(gci) = read_current_gci(&context.storage, &context.identity)? else {
                return Err("There is no save file to export.".to_string());
            };
            let bytes = if include_mods {
                let mod_files = read_mod_files(&context.storage, &context.identity)?;
                pack_dusksave(&gci, &mod_files)?
            } else {
                gci
            };
            write_bytes(Path::new(dest), &bytes)?;
            ok("Exported.".to_string())
        })();
        Some(result_json_message(&outcome))
    }

    pub fn import(core: &LinkedCore, name: &str, src: &str, mod_action: i32) -> Option<Value> {
        let outcome: Res<()> = (|| {
            let context = save_context(core, name)?;
            let artifact = read_artifact(Path::new(src))?;
            let action = match mod_action {
                1 => ModDataAction::Clear,
                2 => ModDataAction::Keep,
                _ => ModDataAction::Replace,
            };
            apply_artifact(&context.storage, &context.identity, &artifact, action, true)
        })();
        Some(result_json(&outcome))
    }

    pub fn backup_create(core: &LinkedCore, name: &str) -> Option<Value> {
        let outcome: Res<()> = (|| {
            let context = save_context(core, name)?;
            ensure_write_allowed(&context.storage)?;
            match backup_existing_save(&context.storage, &context.identity)? {
                Some(_) => Ok(()),
                None => Err("There is no save file to back up.".to_string()),
            }
        })();
        Some(result_json(&outcome))
    }

    pub fn backups(core: &LinkedCore, name: &str) -> Option<Value> {
        let outcome: Res<Vec<(PathBuf, String, u64)>> = (|| {
            let context = save_context(core, name)?;
            list_backups(&context.storage, &context.identity)
        })();
        Some(match outcome {
            Ok(backups) => json!({
                "ok": true,
                "error": "",
                "backups": backups.iter().map(|(path, name, modified)| {
                    json!({"name": name, "path": path.to_string_lossy(), "modified": modified})
                }).collect::<Vec<_>>(),
            }),
            Err(message) => json!({"ok": false, "error": message, "backups": []}),
        })
    }

    pub fn backup_restore(core: &LinkedCore, name: &str, path: &str) -> Option<Value> {
        let outcome: Res<()> = (|| {
            let context = save_context(core, name)?;
            let artifact = read_artifact(Path::new(path))?;
            if artifact.kind != ArtifactKind::DuskSave {
                return Err("The selected backup is not a Dusklight save.".to_string());
            }
            apply_artifact(
                &context.storage,
                &context.identity,
                &artifact,
                ModDataAction::Replace,
                false,
            )
        })();
        Some(result_json(&outcome))
    }

    pub fn backup_delete(core: &LinkedCore, name: &str, path: &str) -> Option<Value> {
        let outcome: Res<()> = (|| {
            let context = save_context(core, name)?;
            let path = Path::new(path);
            if path.parent() != Some(backup_directory(&context.storage).as_path())
                || path.extension().is_none_or(|ext| ext != "dusksave")
            {
                return Err("The backup path is invalid.".to_string());
            }
            std::fs::remove_file(path)
                .map_err(|e| format!("The backup could not be deleted: {e}"))?;
            Ok(())
        })();
        Some(result_json(&outcome))
    }
}

#[cfg(feature = "real-core")]
pub use imp::{backup_create, backup_delete, backup_restore, backups, delete, export, import, snapshot};
