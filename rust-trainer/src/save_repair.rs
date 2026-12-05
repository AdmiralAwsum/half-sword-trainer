use crate::memory::any_game_running;
use crate::sha256;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Storage::FileSystem::{
    MoveFileExW, ReplaceFileW, FILE_SHARE_DELETE, FILE_SHARE_READ, MOVEFILE_REPLACE_EXISTING,
    MOVEFILE_WRITE_THROUGH, REPLACEFILE_WRITE_THROUGH,
};

const SAVE_CLASS: &str = "/Game/Blueprints/SaveGame/SG_GameProgress.SG_GameProgress_C";
const CHARACTER_STRUCT: &str = "/Game/Blueprints/Structure/Passports/Str_Passport_Character1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveBloatInfo {
    pub file_bytes: u64,
    pub dead_opponents: i32,
    pub opponent_bytes: i32,
}

impl SaveBloatInfo {
    pub fn repaired_bytes(&self) -> u64 {
        self.file_bytes
            .saturating_sub(self.opponent_bytes as u64)
            .saturating_add(4)
    }
}

#[derive(Debug, Clone)]
pub struct SaveRepairResult {
    pub before: SaveBloatInfo,
    pub backup_path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
struct PropertyType {
    name: String,
    parameters: Vec<PropertyType>,
}

#[derive(Debug, Clone, Copy)]
struct Layout {
    info: SaveBloatInfo,
    size_offset: u64,
    data_offset: u64,
}

#[derive(Debug)]
pub enum SaveRepairError {
    InvalidData(String),
    Io(io::Error),
    Other(String),
}

impl std::fmt::Display for SaveRepairError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidData(msg) | Self::Other(msg) => f.write_str(msg),
            Self::Io(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for SaveRepairError {}

impl From<io::Error> for SaveRepairError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

pub fn default_save_path() -> PathBuf {
    let local_app_data = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    local_app_data
        .join("HalfSwordUE5")
        .join("Saved")
        .join("SaveGames")
        .join("GameProgress.sav")
}

pub fn app_dir() -> PathBuf {
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn ensure_game_closed() -> Result<(), SaveRepairError> {
    if any_game_running() {
        return Err(SaveRepairError::Other(
            "Close Half Sword completely before repairing its save. Do not launch it until the repair finishes."
                .into(),
        ));
    }
    Ok(())
}

pub fn inspect(path: &Path) -> Result<SaveBloatInfo, SaveRepairError> {
    let mut source = OpenOptions::new().read(true).open(path)?;
    Ok(read_layout(&mut source)?.info)
}

pub fn repair() -> Result<SaveRepairResult, SaveRepairError> {
    repair_file(
        &default_save_path(),
        &app_dir().join("backups"),
        ensure_game_closed,
    )
}

pub fn unique_stamp() -> String {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let nanos = dur.as_nanos();
    let pid = std::process::id();
    format!("{}-{pid}-{:x}", dur.as_secs(), nanos & 0xFFFF_FFFF)
}

pub fn repair_file<F>(
    path: &Path,
    backup_root: &Path,
    mut ensure_closed: F,
) -> Result<SaveRepairResult, SaveRepairError>
where
    F: FnMut() -> Result<(), SaveRepairError>,
{
    ensure_closed()?;
    let stamp = unique_stamp();
    let temp_name = format!(
        "{}.{}.tmp",
        path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("GameProgress.sav"),
        stamp
    );
    let temporary = path.with_file_name(temp_name);

    struct TempCleanup(PathBuf);
    impl Drop for TempCleanup {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    let _temp_cleanup = TempCleanup(temporary.clone());

    let mut backup: Option<PathBuf> = None;
    let mut replaced = false;

    let result: Result<SaveRepairResult, SaveRepairError> = (|| {
        let layout: Layout;
        let original_hash: [u8; 32];
        let repaired_hash: [u8; 32];

        {
            let mut source = OpenOptions::new().read(true).open(path)?;
            layout = read_layout(&mut source)?;
            if layout.info.dead_opponents == 0 {
                return Ok(SaveRepairResult {
                    before: layout.info,
                    backup_path: None,
                });
            }

            let dir = backup_root.join(format!("save-repair-{}", unique_stamp()));
            fs::create_dir_all(&dir)?;
            let backup_file = dir.join("GameProgress.sav");
            backup = Some(backup_file.clone());

            {
                let mut snapshot = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&backup_file)?;
                source.seek(SeekFrom::Start(0))?;
                io::copy(&mut source, &mut snapshot)?;
                snapshot.sync_all()?;
            }

            source.seek(SeekFrom::Start(0))?;
            original_hash = sha256::hash_reader(&mut source)?;
            {
                let mut check = File::open(&backup_file)?;
                if sha256::hash_reader(&mut check)? != original_hash {
                    return Err(SaveRepairError::Io(io::Error::other(
                        "Save backup verification failed; the original save was not replaced.",
                    )));
                }
            }

            {
                let mut output = OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create_new(true)
                    .open(&temporary)?;
                source.seek(SeekFrom::Start(0))?;
                copy_exact(&mut source, &mut output, layout.size_offset)?;
                output.write_all(&4i32.to_le_bytes())?;
                source.seek(SeekFrom::Current(4))?;
                let between = layout
                    .data_offset
                    .checked_sub(layout.size_offset + 4)
                    .ok_or_else(|| {
                        SaveRepairError::InvalidData("Invalid save offset layout.".into())
                    })?;
                copy_exact(&mut source, &mut output, between)?;
                output.write_all(&0i32.to_le_bytes())?;
                source.seek(SeekFrom::Start(
                    layout.data_offset + layout.info.opponent_bytes as u64,
                ))?;
                io::copy(&mut source, &mut output)?;
                output.sync_all()?;

                verify_replacement(&mut source, &mut output, layout)?;
                output.seek(SeekFrom::Start(0))?;
                repaired_hash = sha256::hash_reader(&mut output)?;
            }

            ensure_closed()?;
        }

        // Lock target against concurrent writers while permitting replacement with FILE_SHARE_DELETE.
        {
            let mut current = OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
                .open(path)?;
            ensure_closed()?;
            if sha256::hash_reader(&mut current)? != original_hash {
                return Err(SaveRepairError::Io(io::Error::other(
                    "The save changed during repair. Nothing was replaced; close the game and retry.",
                )));
            }
            replace_file_atomic(&temporary, path)?;
            replaced = true;
        }

        {
            let mut current = OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ)
                .open(path)?;
            if sha256::hash_reader(&mut current)? != repaired_hash
                || read_layout(&mut current)?.info
                    != (SaveBloatInfo {
                        file_bytes: layout.info.repaired_bytes(),
                        dead_opponents: 0,
                        opponent_bytes: 4,
                    })
            {
                return Err(SaveRepairError::Io(io::Error::other(
                    "The installed repair did not pass readback verification.",
                )));
            }
        }

        Ok(SaveRepairResult {
            before: layout.info,
            backup_path: backup.clone(),
        })
    })();

    if let Err(err) = result {
        if let Some(backup_path) = backup {
            let prefix = if replaced {
                "The save was replaced, but final verification failed."
            } else {
                "The original save was not replaced."
            };
            return Err(SaveRepairError::Other(format!(
                "{prefix} Backup: {}\n{err}",
                backup_path.display()
            )));
        }
        return Err(err);
    }

    result
}

fn to_wide_null(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    wide
}

fn replace_file_atomic(temporary: &Path, target: &Path) -> io::Result<()> {
    let target_w = to_wide_null(target);
    let temp_w = to_wide_null(temporary);
    let ok = unsafe {
        ReplaceFileW(
            target_w.as_ptr(),
            temp_w.as_ptr(),
            std::ptr::null(),
            REPLACEFILE_WRITE_THROUGH,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if ok != 0 {
        return Ok(());
    }
    let err = unsafe { GetLastError() };
    let move_ok = unsafe {
        MoveFileExW(
            temp_w.as_ptr(),
            target_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if move_ok != 0 {
        return Ok(());
    }
    let err2 = unsafe { GetLastError() };
    Err(io::Error::other(format!(
        "Atomic save replacement failed (ReplaceFileW={err}, MoveFileExW={err2})."
    )))
}

fn read_u32_le<R: Read>(r: &mut R) -> Result<u32, SaveRepairError> {
    let mut buf = [0u8; 4];
    r.read_exact(&mut buf).map_err(map_eof)?;
    Ok(u32::from_le_bytes(buf))
}

fn read_i32_le<R: Read>(r: &mut R) -> Result<i32, SaveRepairError> {
    let mut buf = [0u8; 4];
    r.read_exact(&mut buf).map_err(map_eof)?;
    Ok(i32::from_le_bytes(buf))
}

fn read_u8<R: Read>(r: &mut R) -> Result<u8, SaveRepairError> {
    let mut buf = [0u8; 1];
    r.read_exact(&mut buf).map_err(map_eof)?;
    Ok(buf[0])
}

fn map_eof(err: io::Error) -> SaveRepairError {
    if err.kind() == io::ErrorKind::UnexpectedEof {
        SaveRepairError::InvalidData(
            "The save is truncated or contains invalid encoded strings.".into(),
        )
    } else {
        SaveRepairError::Io(err)
    }
}

fn skip_exact<R: Read + Seek>(stream: &mut R, len: u64, count: i64) -> Result<(), SaveRepairError> {
    let pos = stream.stream_position()?;
    if count < 0 || (count as u64) > len.saturating_sub(pos) {
        return Err(SaveRepairError::InvalidData(
            "The save is truncated or contains invalid encoded strings.".into(),
        ));
    }
    stream.seek(SeekFrom::Current(count))?;
    Ok(())
}

fn read_string<R: Read>(r: &mut R) -> Result<String, SaveRepairError> {
    let length = read_i32_le(r)?;
    if length == 0 {
        return Ok(String::new());
    }
    if !(-4096..=4096).contains(&length) {
        return Err(SaveRepairError::InvalidData(
            "Invalid save string length.".into(),
        ));
    }
    let byte_count = if length > 0 {
        length as usize
    } else {
        (-length as usize) * 2
    };
    let mut bytes = vec![0u8; byte_count];
    r.read_exact(&mut bytes).map_err(map_eof)?;
    if length > 0 {
        if bytes.last() != Some(&0) {
            return Err(SaveRepairError::InvalidData(
                "Unterminated save string.".into(),
            ));
        }
        String::from_utf8(bytes[..byte_count - 1].to_vec()).map_err(|_| {
            SaveRepairError::InvalidData(
                "The save is truncated or contains invalid encoded strings.".into(),
            )
        })
    } else {
        if bytes.len() < 2 || bytes[bytes.len() - 1] != 0 || bytes[bytes.len() - 2] != 0 {
            return Err(SaveRepairError::InvalidData(
                "Unterminated save string.".into(),
            ));
        }
        let units: Vec<u16> = bytes[..byte_count - 2]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16(&units).map_err(|_| {
            SaveRepairError::InvalidData(
                "The save is truncated or contains invalid encoded strings.".into(),
            )
        })
    }
}

fn read_type<R: Read>(
    r: &mut R,
    depth: usize,
    budget: &mut i32,
) -> Result<PropertyType, SaveRepairError> {
    *budget -= 1;
    if depth > 16 || *budget < 0 {
        return Err(SaveRepairError::InvalidData(
            "Save property type is too complex.".into(),
        ));
    }
    let name = read_string(r)?;
    let count = read_i32_le(r)?;
    if name.is_empty() || !(0..=16).contains(&count) {
        return Err(SaveRepairError::InvalidData(
            "Invalid save property type.".into(),
        ));
    }
    let mut parameters = Vec::with_capacity(count as usize);
    for _ in 0..count {
        parameters.push(read_type(r, depth + 1, budget)?);
    }
    Ok(PropertyType { name, parameters })
}

fn is_hyphenated_guid(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (i, &b) in bytes.iter().enumerate() {
        if matches!(i, 8 | 13 | 18 | 23) {
            if b != b'-' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

fn is_character_array(prop_type: &PropertyType) -> bool {
    if prop_type.name != "ArrayProperty" || prop_type.parameters.len() != 1 {
        return false;
    }
    let element = &prop_type.parameters[0];
    if element.name != "StructProperty" || element.parameters.len() != 2 {
        return false;
    }
    let structure = &element.parameters[0];
    structure.name == "Str_Passport_Character1"
        && structure.parameters.len() == 1
        && structure.parameters[0].name == CHARACTER_STRUCT
        && structure.parameters[0].parameters.is_empty()
        && is_hyphenated_guid(&element.parameters[1].name)
        && element.parameters[1].parameters.is_empty()
}

fn read_layout<R: Read + Seek>(stream: &mut R) -> Result<Layout, SaveRepairError> {
    let len = stream.seek(SeekFrom::End(0))?;
    stream.seek(SeekFrom::Start(0))?;

    if read_u32_le(stream)? != 0x5341_5647
        || read_i32_le(stream)? != 3
        || read_i32_le(stream)? != 522
        || read_i32_le(stream)? != 1012
    {
        return Err(SaveRepairError::InvalidData(
            "Unsupported save format. Expected the verified Half Sword UE5 GVAS layout.".into(),
        ));
    }
    skip_exact(stream, len, 10)?;
    let _ = read_string(stream)?;
    if read_i32_le(stream)? != 3 {
        return Err(SaveRepairError::InvalidData(
            "Unsupported save custom-version format.".into(),
        ));
    }
    let versions = read_i32_le(stream)?;
    if !(0..=4096).contains(&versions) {
        return Err(SaveRepairError::InvalidData(
            "Invalid save custom-version count.".into(),
        ));
    }
    skip_exact(stream, len, i64::from(versions) * 20)?;
    if read_string(stream)? != SAVE_CLASS || read_u8(stream)? != 0 {
        return Err(SaveRepairError::InvalidData(
            "Not a supported SG_GameProgress_C save.".into(),
        ));
    }

    let mut found: Option<Layout> = None;
    for _ in 0..4096 {
        let name = read_string(stream)?;
        if name == "None" {
            let pos = stream.stream_position()?;
            if len.saturating_sub(pos) != 4 || read_i32_le(stream)? != 0 {
                return Err(SaveRepairError::InvalidData(
                    "Unexpected data after the save property terminator.".into(),
                ));
            }
            return found.ok_or_else(|| {
                SaveRepairError::InvalidData(
                    "The save has no top-level Dead Opponents property.".into(),
                )
            });
        }
        if name.is_empty() {
            return Err(SaveRepairError::InvalidData(
                "Empty save property name.".into(),
            ));
        }
        let mut budget = 256;
        let prop_type = read_type(stream, 0, &mut budget)?;
        let size_offset = stream.stream_position()?;
        let size = read_i32_le(stream)?;
        let flags = read_u8(stream)?;
        if (flags & !0x13) != 0 || ((flags & 0x10) != 0 && prop_type.name != "BoolProperty") {
            return Err(SaveRepairError::InvalidData(format!(
                "Unsupported serialization flags for {name}."
            )));
        }
        if (flags & 1) != 0 {
            skip_exact(stream, len, 4)?;
        }
        if (flags & 2) != 0 {
            skip_exact(stream, len, 16)?;
        }
        let data_offset = stream.stream_position()?;
        if size < 0 || (size as u64) > len.saturating_sub(data_offset) {
            return Err(SaveRepairError::InvalidData(format!(
                "Invalid serialized size for {name}."
            )));
        }
        if name == "Dead Opponents" {
            if found.is_some() || flags != 0 || size < 4 || !is_character_array(&prop_type) {
                return Err(SaveRepairError::InvalidData(
                    "Unsupported or duplicate Dead Opponents array.".into(),
                ));
            }
            let count = read_i32_le(stream)?;
            if count < 0 || (if count == 0 { size != 4 } else { count > (size - 4) / 9 }) {
                return Err(SaveRepairError::InvalidData(
                    "Invalid Dead Opponents array count or payload.".into(),
                ));
            }
            found = Some(Layout {
                info: SaveBloatInfo {
                    file_bytes: len,
                    dead_opponents: count,
                    opponent_bytes: size,
                },
                size_offset,
                data_offset,
            });
        }
        stream.seek(SeekFrom::Start(data_offset + size as u64))?;
    }

    Err(SaveRepairError::InvalidData(
        "Too many top-level save properties.".into(),
    ))
}

fn copy_exact<R: Read, W: Write>(
    source: &mut R,
    dest: &mut W,
    mut count: u64,
) -> Result<(), SaveRepairError> {
    let mut buf = [0u8; 81_920];
    while count > 0 {
        let want = (count as usize).min(buf.len());
        let n = source.read(&mut buf[..want])?;
        if n == 0 {
            return Err(SaveRepairError::InvalidData(
                "Unexpected end of save stream while copying.".into(),
            ));
        }
        dest.write_all(&buf[..n])?;
        count -= n as u64;
    }
    Ok(())
}

fn verify_replacement<R: Read + Seek>(
    original: &mut R,
    repaired: &mut R,
    layout: Layout,
) -> Result<(), SaveRepairError> {
    let actual = read_layout(repaired)?;
    if actual.info
        != (SaveBloatInfo {
            file_bytes: layout.info.repaired_bytes(),
            dead_opponents: 0,
            opponent_bytes: 4,
        })
        || actual.size_offset != layout.size_offset
        || actual.data_offset != layout.data_offset
    {
        return Err(SaveRepairError::InvalidData(
            "Repaired array layout verification failed.".into(),
        ));
    }

    compare_bytes(original, repaired, 0, 0, layout.size_offset)?;
    let mid_start = layout.size_offset + 4;
    let mid_len = layout.data_offset - mid_start;
    compare_bytes(original, repaired, mid_start, mid_start, mid_len)?;
    let suffix_orig = layout.data_offset + layout.info.opponent_bytes as u64;
    let suffix_len = layout.info.file_bytes - suffix_orig;
    compare_bytes(
        original,
        repaired,
        suffix_orig,
        layout.data_offset + 4,
        suffix_len,
    )?;
    Ok(())
}

fn compare_bytes<R: Read + Seek>(
    first: &mut R,
    second: &mut R,
    first_offset: u64,
    second_offset: u64,
    mut count: u64,
) -> Result<(), SaveRepairError> {
    first.seek(SeekFrom::Start(first_offset))?;
    second.seek(SeekFrom::Start(second_offset))?;
    let mut left = [0u8; 81_920];
    let mut right = [0u8; 81_920];
    while count > 0 {
        let size = (count as usize).min(left.len());
        first.read_exact(&mut left[..size]).map_err(map_eof)?;
        second.read_exact(&mut right[..size]).map_err(map_eof)?;
        if left[..size] != right[..size] {
            return Err(SaveRepairError::InvalidData(
                "Repair would change data outside Dead Opponents.".into(),
            ));
        }
        count -= size as u64;
    }
    Ok(())
}

// ============================================================================
// Self-tests & verification suite
// ============================================================================

fn write_gvas_str(buf: &mut Vec<u8>, value: &str, wide: bool) {
    if wide {
        let mut units: Vec<u16> = value.encode_utf16().collect();
        units.push(0);
        buf.extend_from_slice(&(-(units.len() as i32)).to_le_bytes());
        for u in units {
            buf.extend_from_slice(&u.to_le_bytes());
        }
    } else {
        let bytes = value.as_bytes();
        buf.extend_from_slice(&((bytes.len() as i32) + 1).to_le_bytes());
        buf.extend_from_slice(bytes);
        buf.push(0);
    }
}

fn write_gvas_prop(buf: &mut Vec<u8>, name: &str, kind: &str, payload: &[u8], wide: bool) {
    write_gvas_str(buf, name, wide);
    write_gvas_str(buf, kind, false);
    buf.extend_from_slice(&0i32.to_le_bytes());
    buf.extend_from_slice(&(payload.len() as i32).to_le_bytes());
    buf.push(0);
    buf.extend_from_slice(payload);
}

fn fixture(
    count: i32,
    property_name: &str,
    element_name: &str,
    duplicate: bool,
    flags: u8,
    extra_payload: bool,
) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&0x5341_5647u32.to_le_bytes());
    buf.extend_from_slice(&3i32.to_le_bytes());
    buf.extend_from_slice(&522i32.to_le_bytes());
    buf.extend_from_slice(&1012i32.to_le_bytes());
    buf.extend_from_slice(&[0u8; 10]);
    write_gvas_str(&mut buf, "++Halfsword+Main", false);
    buf.extend_from_slice(&3i32.to_le_bytes());
    buf.extend_from_slice(&0i32.to_le_bytes());
    write_gvas_str(&mut buf, SAVE_CLASS, false);
    buf.push(0);
    write_gvas_prop(
        &mut buf,
        "Player Character",
        "StrProperty",
        b"nested Dead Opponents decoy",
        false,
    );
    write_gvas_prop(
        &mut buf,
        "Player Funds",
        "IntProperty",
        &12345i32.to_le_bytes(),
        false,
    );

    let write_opponents = |out: &mut Vec<u8>| {
        write_gvas_str(out, property_name, false);
        write_gvas_str(out, "ArrayProperty", false);
        out.extend_from_slice(&1i32.to_le_bytes());
        write_gvas_str(out, "StructProperty", false);
        out.extend_from_slice(&2i32.to_le_bytes());
        write_gvas_str(out, element_name, false);
        out.extend_from_slice(&1i32.to_le_bytes());
        write_gvas_str(out, CHARACTER_STRUCT, false);
        out.extend_from_slice(&0i32.to_le_bytes());
        write_gvas_str(out, "186c699a-4d6a-f0e8-1522-929b3295615b", false);
        out.extend_from_slice(&0i32.to_le_bytes());
        let byte_size = 4 + count.max(0) * 9 + if extra_payload { 1 } else { 0 };
        out.extend_from_slice(&byte_size.to_le_bytes());
        out.push(flags);
        out.extend_from_slice(&count.to_le_bytes());
        for _ in 0..count {
            write_gvas_str(out, "None", false);
        }
        if extra_payload {
            out.push(0);
        }
    };

    write_opponents(&mut buf);
    if duplicate {
        write_opponents(&mut buf);
    }
    write_gvas_prop(
        &mut buf,
        "Reputation on Rank",
        "IntProperty",
        &1806i32.to_le_bytes(),
        false,
    );
    write_gvas_prop(
        &mut buf,
        "Inventory \u{00c4}",
        "StrProperty",
        &[0, 4, 9, 255],
        true,
    );
    write_gvas_str(&mut buf, "None", false);
    buf.extend_from_slice(&0i32.to_le_bytes());
    buf
}

fn default_fixture(count: i32) -> Vec<u8> {
    fixture(
        count,
        "Dead Opponents",
        "Str_Passport_Character1",
        false,
        0,
        false,
    )
}

pub fn verify_self_tests(log: &mut dyn Write) -> Result<(), String> {
    let dir = env::temp_dir().join(format!("HalfSword-rust-save-tests-{}", unique_stamp()));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    struct DirCleanup(PathBuf);
    impl Drop for DirCleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = DirCleanup(dir.clone());

    let path = dir.join("GameProgress.sav");
    let backups = dir.join("backups");
    let original = default_fixture(2);
    fs::write(&path, &original).map_err(|e| e.to_string())?;

    let mut guards = 0;
    let result = repair_file(&path, &backups, || {
        guards += 1;
        Ok(())
    })
    .map_err(|e| e.to_string())?;

    let backup_path = result
        .backup_path
        .as_ref()
        .ok_or_else(|| "Expected backup path.".to_string())?;
    if guards != 3
        || result.before.dead_opponents != 2
        || fs::read(backup_path).map_err(|e| e.to_string())? != original
        || fs::read(&path).map_err(|e| e.to_string())? != default_fixture(0)
    {
        return Err("Save repair did not preserve the backup and all unrelated bytes.".into());
    }

    let empty = repair_file(&path, &backups, || Ok(())).map_err(|e| e.to_string())?;
    if empty.backup_path.is_some()
        || empty.before.dead_opponents != 0
        || fs::read(&path).map_err(|e| e.to_string())? != default_fixture(0)
    {
        return Err("Repairing an empty opponent array was not a no-op.".into());
    }
    let _ = writeln!(
        log,
        "PASS save repair clears only the top-level opponent array, preserves all other bytes and a verified original backup; repeat repair is a no-op."
    );

    let mut bad_truncated = original.clone();
    bad_truncated.pop();
    let mut bad_trailing = original.clone();
    bad_trailing.push(1);
    let mut bad_version = original.clone();
    bad_version[12] = 0;

    let malformed = vec![
        fixture(
            2,
            "Other History",
            "Str_Passport_Character1",
            false,
            0,
            false,
        ),
        fixture(
            2,
            "Dead Opponents",
            "WrongCharacterStruct",
            false,
            0,
            false,
        ),
        fixture(
            2,
            "Dead Opponents",
            "Str_Passport_Character1",
            true,
            0,
            false,
        ),
        fixture(
            2,
            "Dead Opponents",
            "Str_Passport_Character1",
            false,
            4,
            false,
        ),
        default_fixture(-1),
        fixture(
            0,
            "Dead Opponents",
            "Str_Passport_Character1",
            false,
            0,
            true,
        ),
        bad_truncated,
        bad_trailing,
        bad_version,
    ];

    for bytes in malformed {
        fs::write(&path, &bytes).map_err(|e| e.to_string())?;
        if repair_file(&path, &backups, || Ok(())).is_ok() {
            return Err("An unsupported or damaged save was accepted.".into());
        }
        if fs::read(&path).map_err(|e| e.to_string())? != bytes {
            return Err("A rejected save was changed.".into());
        }
    }
    let _ = writeln!(
        log,
        "PASS missing/duplicate/wrong-type arrays, unsupported flags/version, malformed counts and truncated/trailing data are refused without modifying the save."
    );

    fs::write(&path, &original).map_err(|e| e.to_string())?;
    let not_dir = dir.join("not-a-backup-directory");
    fs::write(&not_dir, "blocked").map_err(|e| e.to_string())?;
    if repair_file(&path, &not_dir, || Ok(())).is_ok() {
        return Err("Save repair succeeded despite blocked backup directory.".into());
    }

    for fail_at in 1..=3 {
        let mut checks = 0;
        let res = repair_file(&path, &backups, || {
            checks += 1;
            if checks == fail_at {
                Err(SaveRepairError::Other("Simulated game launch.".into()))
            } else {
                Ok(())
            }
        });
        if res.is_ok() {
            return Err("Save repair succeeded despite simulated game launch.".into());
        }
        if fs::read(&path).map_err(|e| e.to_string())? != original {
            return Err("A game launch or backup failure did not leave the original intact.".into());
        }
    }

    let leftover_tmp = fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .any(|e| {
            e.file_name()
                .to_string_lossy()
                .ends_with(".tmp")
        });
    if leftover_tmp {
        return Err("Repair left an unfinished temporary save behind.".into());
    }
    let _ = writeln!(
        log,
        "PASS backup failures and game-closed checks at each repair stage abort without replacing the original; temporary files are cleaned."
    );
    Ok(())
}

pub fn verify_save_copy(log: &mut dyn Write) -> Result<(), String> {
    let real_path = default_save_path();
    let dir = env::temp_dir().join(format!("HalfSword-rust-save-copy-{}", unique_stamp()));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    struct DirCleanup(PathBuf);
    impl Drop for DirCleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = DirCleanup(dir.clone());

    let copy = dir.join("GameProgress.sav");
    let original_hash = {
        let mut orig = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&real_path)
            .map_err(|e| format!("Failed to open {}: {e}", real_path.display()))?;
        let hash = sha256::hash_reader(&mut orig).map_err(|e| e.to_string())?;
        orig.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        let mut out = File::create(&copy).map_err(|e| e.to_string())?;
        io::copy(&mut orig, &mut out).map_err(|e| e.to_string())?;
        out.sync_all().map_err(|e| e.to_string())?;
        hash
    };

    let result = repair_file(&copy, &dir.join("backups"), || Ok(())).map_err(|e| e.to_string())?;
    let actual = inspect(&copy).map_err(|e| e.to_string())?;
    if actual.dead_opponents != 0 || actual.file_bytes != result.before.repaired_bytes() {
        return Err("Real-save copy repair failed.".into());
    }
    if let Some(backup_path) = &result.backup_path {
        let mut backup = File::open(backup_path).map_err(|e| e.to_string())?;
        if sha256::hash_reader(&mut backup).map_err(|e| e.to_string())? != original_hash {
            return Err("Real-save copy backup differs from the original.".into());
        }
    }
    let mut unchanged = File::open(&real_path).map_err(|e| e.to_string())?;
    if sha256::hash_reader(&mut unchanged).map_err(|e| e.to_string())? != original_hash {
        return Err("The original save changed while testing its copy.".into());
    }

    let _ = writeln!(
        log,
        "PASS real-save copy: {} -> 0 Dead Opponents; {} -> {} bytes. Backup hash and unrelated bytes verified; original save unchanged.",
        result.before.dead_opponents, result.before.file_bytes, actual.file_bytes
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_test_suite() {
        let mut out = Vec::new();
        verify_self_tests(&mut out).expect("save_repair self-tests failed");
    }
}
