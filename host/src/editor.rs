//! Save editor over the game's live save data.
//!
//! The save structs are plain data at fixed offsets inside
//! `g_dComIfG_gameInfo` (info at 0, savedata at 0, player at 0), so the
//! editor reads and writes fields directly. Multi-byte fields are stored
//! big-endian in memory (`BE<T>` in the game headers); reads and writes
//! below convert explicitly. Stage labels and the clothes change (which
//! touch the player actor) go through the small producers in editor.cpp.

#[cfg(feature = "real-core")]
use crate::editor_items::*;

#[cfg(not(feature = "real-core"))]
pub fn snapshot() -> Option<serde_json::Value> {
    None
}

#[cfg(not(feature = "real-core"))]
pub fn set_string(_key: &str, _value: &str) -> bool {
    false
}

#[cfg(not(feature = "real-core"))]
pub fn set_number(_key: &str, _value: i64) -> bool {
    false
}

#[cfg(not(feature = "real-core"))]
pub fn set_bool(_key: &str, _value: bool) -> bool {
    false
}

#[cfg(not(feature = "real-core"))]
pub fn toggle_group(_group: &str, _index: i32, _on: bool) -> bool {
    false
}

#[cfg(not(feature = "real-core"))]
pub fn item_bit(_item_id: i32, _on: bool) -> bool {
    false
}

#[cfg(not(feature = "real-core"))]
pub fn items_all(_owned: bool) {}

#[cfg(not(feature = "real-core"))]
pub fn bug_toggle(_species: i32, _field: i32, _on: bool) -> bool {
    false
}

#[cfg(feature = "real-core")]
mod imp {
    use super::super::editor_items::*;
    use serde_json::{Value, json};

    unsafe extern "C" {
        static mut g_dComIfG_gameInfo: u8;
    }

    unsafe extern "C" {
        #[link_name = "_Z22dComIfGp_setSelectItemi"]
        fn dComIfGp_setSelectItem(index: i32);
    }

    const STATUS_A: usize = 0x00;
    const STATUS_B: usize = 0x28;
    const HORSE_PLACE: usize = 0x40;
    const RETURN_PLACE: usize = 0x58;
    const ITEM: usize = 0x9C;
    const GET_ITEM: usize = 0xCC;
    const ITEM_RECORD: usize = 0xEC;
    const ITEM_MAX: usize = 0xF8;
    const COLLECT: usize = 0x100;
    const LETTER: usize = 0x11C;
    const FISHING: usize = 0x16C;
    const PLAYER_INFO: usize = 0x1A0;
    const CONFIG: usize = 0x1E0;
    const EVENT: usize = 0x7F0;
    const MINIGAME: usize = 0x940;

    fn base() -> *mut u8 {
        // dSv_info_c pads 0x48 bytes before mSavedata in PARTIAL_DEBUG
        // builds (always on), so savedata/player start at info + 0x48.
        unsafe { std::ptr::addr_of_mut!(g_dComIfG_gameInfo).add(0x48) }
    }

    unsafe fn rd_u8(off: usize) -> u8 {
        unsafe { *base().add(off) }
    }

    unsafe fn wr_u8(off: usize, value: u8) {
        unsafe { *base().add(off) = value };
    }

    unsafe fn rd_be_u16(off: usize) -> u16 {
        let bytes = unsafe { std::slice::from_raw_parts(base().add(off), 2) };
        u16::from_be_bytes([bytes[0], bytes[1]])
    }

    unsafe fn wr_be_u16(off: usize, value: u16) {
        let bytes = value.to_be_bytes();
        unsafe {
            *base().add(off) = bytes[0];
            *base().add(off + 1) = bytes[1];
        }
    }

    unsafe fn rd_be_i16(off: usize) -> i16 {
        unsafe { rd_be_u16(off) as i16 }
    }

    unsafe fn wr_be_i16(off: usize, value: i16) {
        unsafe { wr_be_u16(off, value as u16) };
    }

    unsafe fn rd_be_u32(off: usize) -> u32 {
        let bytes = unsafe { std::slice::from_raw_parts(base().add(off), 4) };
        u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    }

    unsafe fn wr_be_u32(off: usize, value: u32) {
        let bytes = value.to_be_bytes();
        unsafe {
            for (i, byte) in bytes.iter().enumerate() {
                *base().add(off + i) = *byte;
            }
        }
    }

    unsafe fn rd_be_f32(off: usize) -> f32 {
        f32::from_bits(unsafe { rd_be_u32(off) })
    }

    unsafe fn wr_be_f32(off: usize, value: f32) {
        unsafe { wr_be_u32(off, value.to_bits()) };
    }

    unsafe fn rd_fixed(off: usize, len: usize) -> String {
        let bytes = unsafe { std::slice::from_raw_parts(base().add(off), len) };
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(len);
        String::from_utf8_lossy(&bytes[..end]).into_owned()
    }

    unsafe fn wr_fixed(off: usize, len: usize, value: &str) {
        let bytes = value.as_bytes();
        let count = bytes.len().min(len - 1);
        unsafe {
            for i in 0..len {
                *base().add(off + i) = 0;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), base().add(off), count);
        }
    }

    unsafe fn is_item_first_bit(item: u8) -> bool {
        let index = (item / 32) as usize;
        let bit = item % 32;
        let flags_before = GET_ITEM + index * 4;
        let _ = flags_before;
        let flags = unsafe { rd_be_u32(GET_ITEM + index * 4) };
        flags & (1u32 << bit) != 0
    }

    unsafe fn set_item_first_bit(item: u8, owned: bool) {
        let off = GET_ITEM + (item / 32) as usize * 4;
        let mask = 1u32 << (item % 32);
        let mut flags = unsafe { rd_be_u32(off) };
        if owned {
            flags |= mask;
        } else {
            flags &= !mask;
        }
        unsafe { wr_be_u32(off, flags) };
    }

    unsafe fn is_event_bit(flag: u16) -> bool {
        let byte = unsafe { rd_u8(EVENT + (flag >> 8) as usize) };
        byte & (flag as u8) != 0
    }

    unsafe fn set_event_bit(flag: u16, enabled: bool) {
        let off = EVENT + (flag >> 8) as usize;
        let mask = flag as u8;
        let mut byte = unsafe { rd_u8(off) };
        if enabled {
            byte |= mask;
        } else {
            byte &= !mask;
        }
        unsafe { wr_u8(off, byte) };
    }

    unsafe fn is_letter_get_flag(index: usize) -> bool {
        let flags = unsafe { rd_be_u32(LETTER + (index >> 5) * 4) };
        flags & (1u32 << (index & 0x1F)) != 0
    }

    unsafe fn letter_received_count() -> u8 {
        let mut count = 0u8;
        for index in 0..64 {
            if unsafe { is_letter_get_flag(index) } {
                count += 1;
            }
        }
        count
    }

    unsafe fn set_letter_get_flag(index: usize, received: bool) {
        if received {
            let off = LETTER + (index >> 5) * 4;
            let flags = unsafe { rd_be_u32(off) } | (1u32 << (index & 0x1F));
            unsafe { wr_be_u32(off, flags) };
            let slot = unsafe { letter_received_count() }.saturating_sub(1) as usize;
            if slot < 64 {
                unsafe { wr_u8(LETTER + 0x10 + slot, (index + 1) as u8) };
            }
        } else {
            if !unsafe { is_letter_get_flag(index) } {
                return;
            }
            let off = LETTER + (index >> 5) * 4;
            let flags = unsafe { rd_be_u32(off) } & !(1u32 << (index & 0x1F));
            unsafe { wr_be_u32(off, flags) };
            for slot in 0..64usize {
                if unsafe { rd_u8(LETTER + 0x10 + slot) } == (index + 1) as u8 {
                    for next in slot..63 {
                        let value = unsafe { rd_u8(LETTER + 0x10 + next + 1) };
                        unsafe { wr_u8(LETTER + 0x10 + next, value) };
                    }
                    unsafe { wr_u8(LETTER + 0x10 + 63, 0) };
                    break;
                }
            }
        }
    }

    unsafe fn set_line_up_item() {
        const ORDER: [usize; 23] = [
            10, 8, 6, 2, 9, 4, 3, 0, 1, 23, 20, 5, 15, 16, 17, 11, 12, 13, 14, 19, 18, 22, 21,
        ];
        for slot in 0..24 {
            unsafe { wr_u8(ITEM + 0x18 + slot, ITEM_NONE) };
        }
        let mut slot_idx = 0;
        for current in ORDER {
            if unsafe { rd_u8(ITEM + current) } != ITEM_NONE {
                unsafe { wr_u8(ITEM + 0x18 + slot_idx, current as u8) };
                slot_idx += 1;
            }
        }
    }

    unsafe fn set_item(slot: i32, item: u8) {
        if slot >= 0 && slot < 24 {
            unsafe { wr_u8(ITEM + slot as usize, item) };
            unsafe { set_line_up_item() };
        }
        for index in 0..3i32 {
            if slot == unsafe { rd_u8(STATUS_A + 0x0B + index as usize) } as i32 {
                unsafe { dComIfGp_setSelectItem(index) };
            }
        }
    }

    unsafe fn is_collect(collect_type: usize, item: u8) -> bool {
(unsafe { rd_u8(COLLECT + collect_type) & (1u8 << item) }) != 0
    }

    unsafe fn set_collect(collect_type: usize, item: u8, owned: bool) {
        let off = COLLECT + collect_type;
        let mut value = unsafe { rd_u8(off) };
        if owned {
            value |= 1u8 << item;
        } else {
            value &= !(1u8 << item);
        }
        unsafe { wr_u8(off, value) };
    }

    fn item_name(id: u8) -> String {
        ITEMS
            .iter()
            .find(|(entry_id, _, _)| *entry_id == id)
            .map(|(_, name, _)| (*name).to_string())
            .unwrap_or_else(|| format!("Item {id}"))
    }

    fn can_edit(item_id: u8, name: &str) -> bool {
        item_id < 254 && name != "Reserved"
    }

    fn stage_label(file: &str, internal: bool) -> String {
        let file = std::ffi::CString::new(file).unwrap_or_default();
        let mut buf = vec![0u8; 1024];
        let written = unsafe {
            crate::bridge::ffi::dusk_editor_stage_label(
                file.as_ptr() as *const u8,
                internal,
                buf.as_mut_ptr(),
                buf.len() as u32,
            )
        } as usize;
        buf.truncate(written.min(buf.len()));
        String::from_utf8_lossy(&buf).into_owned()
    }

    fn daytime() -> (i64, i64) {
        let time = unsafe { rd_be_f32(STATUS_B + 0x0C) };
        let hour = (time / 15.0f32) as i64;
        let rest = ((time * 1_000_000.0f32) as i32 % 15_000_000) as f32 / 1_000_000.0f32;
        let minute = (rest / 15.0f32 * 60.0f32) as i64;
        (hour, minute)
    }

    fn set_clock_time(hour: i64, minute: i64) {
        let hour = hour.clamp(0, 23) as f32;
        let minute = minute.clamp(0, 59) as f32;
        let value = hour * 15.0 + minute / 60.0 * 15.0;
        unsafe { wr_be_f32(STATUS_B + 0x0C, value) };
    }

    fn rupee_max(wallet_size: u8) -> u16 {
        let bigger = crate::core::Core::settings_snapshot(&crate::core::LinkedCore::new())
            .and_then(|settings| {
                settings
                    .get("game.biggerWallets")
                    .and_then(|value| value.as_bool())
            })
            .unwrap_or(false);
        match wallet_size {
            0 => {
                if bigger {
                    500
                } else {
                    300
                }
            }
            1 => {
                if bigger {
                    1000
                } else {
                    600
                }
            }
            2 => {
                if bigger {
                    2000
                } else {
                    1000
                }
            }
            _ => 0,
        }
    }

    pub fn snapshot() -> Option<Value> {
        let mut out = serde_json::Map::new();
        out.insert("available".into(), json!(true));
        let equip_items: Vec<Value> = ITEMS
            .iter()
            .filter(|(_, _, equip)| *equip)
            .map(|(id, name, _)| json!({"id": id, "name": name}))
            .collect();
        out.insert("equipItems".into(), Value::Array(equip_items));
        let all_items: Vec<Value> = ITEMS
            .iter()
            .filter(|(id, name, _)| can_edit(*id, name))
            .map(|(id, name, _)| {
                json!({"id": id, "name": name, "owned": unsafe { is_item_first_bit(*id) }})
            })
            .collect();
        out.insert("allItems".into(), Value::Array(all_items));

        let (hour, minute) = daytime();
        let wallet = unsafe { rd_u8(STATUS_A + 0x19) };
        let transform_flag = unsafe { rd_u8(STATUS_B + 0x08) };
        let dark_flag = unsafe { rd_u8(STATUS_B + 0x09) };
        let slots: Vec<Value> = (0..24)
            .map(|slot| json!(unsafe { rd_u8(ITEM + slot) }))
            .collect();
        let horse_pos = format!(
            "{}, {}, {}",
            unsafe { rd_be_f32(HORSE_PLACE) },
            unsafe { rd_be_f32(HORSE_PLACE + 4) },
            unsafe { rd_be_f32(HORSE_PLACE + 8) }
        );
        let group = |entries: &[u8]| -> Vec<Value> {
            entries
                .iter()
                .map(|id| {
                    json!({"id": id, "name": item_name(*id), "owned": unsafe { is_item_first_bit(*id) }})
                })
                .collect()
        };
        let bugs: Vec<Value> = BUGS
            .iter()
            .map(|(name, male_item, female_item, male_flag, female_flag)| {
                let male_owned = unsafe { is_item_first_bit(*male_item) };
                let female_owned = unsafe { is_item_first_bit(*female_item) };
                let male_given = unsafe { is_event_bit(*male_flag) };
                let female_given = unsafe { is_event_bit(*female_flag) };
                let owned = male_owned as i32 + female_owned as i32;
                let given = male_given as i32 + female_given as i32;
                json!({
                    "name": name,
                    "label": format!("{owned} / 2 owned, {given} / 2 given"),
                    "maleOwned": male_owned,
                    "femaleOwned": female_owned,
                    "maleGiven": male_given,
                    "femaleGiven": female_given,
                })
            })
            .collect();
        const FISH: [(&str, usize); 6] = [
            ("Ordon Catfish", 3),
            ("Greengill", 5),
            ("Reekfish", 4),
            ("Hyrule Bass", 0),
            ("Hylian Pike", 2),
            ("Hylian Loach", 1),
        ];
        let fish: Vec<Value> = FISH
            .iter()
            .map(|(name, index)| {
                let caught = unsafe { rd_be_u16(FISHING + index * 2) };
                let biggest = unsafe { rd_u8(FISHING + 0x20 + index) };
                json!({
                    "name": name,
                    "label": format!("{caught} caught, {biggest} cm"),
                    "caught": caught,
                    "biggest": biggest,
                })
            })
            .collect();

        out.insert(
            "playerName".into(),
            json!(unsafe { rd_fixed(PLAYER_INFO + 0x14, 17) }),
        );
        out.insert(
            "horseName".into(),
            json!(unsafe { rd_fixed(PLAYER_INFO + 0x25, 17) }),
        );
        out.insert("maxLife".into(), json!(unsafe { rd_be_u16(STATUS_A) }));
        out.insert("life".into(), json!(unsafe { rd_be_u16(STATUS_A + 2) }));
        out.insert("rupees".into(), json!(unsafe { rd_be_u16(STATUS_A + 4) }));
        out.insert("rupeeMax".into(), json!(rupee_max(wallet)));
        out.insert("maxOil".into(), json!(unsafe { rd_be_u16(STATUS_A + 6) }));
        out.insert("oil".into(), json!(unsafe { rd_be_u16(STATUS_A + 8) }));
        out.insert("equipX".into(), json!(unsafe { rd_u8(STATUS_A + 0x0B) }));
        out.insert("equipY".into(), json!(unsafe { rd_u8(STATUS_A + 0x0C) }));
        out.insert("comboX".into(), json!(unsafe { rd_u8(STATUS_A + 0x0F) }));
        out.insert("comboY".into(), json!(unsafe { rd_u8(STATUS_A + 0x10) }));
        out.insert("clothes".into(), json!(unsafe { rd_u8(STATUS_A + 0x13) }));
        out.insert("sword".into(), json!(unsafe { rd_u8(STATUS_A + 0x14) }));
        out.insert("shield".into(), json!(unsafe { rd_u8(STATUS_A + 0x15) }));
        out.insert("scent".into(), json!(unsafe { rd_u8(STATUS_A + 0x16) }));
        out.insert("wallet".into(), json!(wallet));
        out.insert(
            "form".into(),
            json!(unsafe { rd_u8(STATUS_A + 0x1E) }),
        );
        out.insert("day".into(), json!(unsafe { rd_be_u16(STATUS_B + 0x10) }));
        out.insert("hour".into(), json!(hour));
        out.insert("minute".into(), json!(minute));
        out.insert(
            "transformLevel".into(),
            json!((transform_flag & 0xF).count_ones() as i64),
        );
        out.insert(
            "twilightClear".into(),
            json!((dark_flag & 0x7).count_ones() as i64),
        );
        out.insert(
            "roomNo".into(),
            json!(unsafe { rd_u8(RETURN_PLACE + 9) as i8 }),
        );
        out.insert(
            "spawnId".into(),
            json!(unsafe { rd_u8(RETURN_PLACE + 8) }),
        );
        out.insert("horsePos".into(), json!(horse_pos));
        out.insert(
            "horseAngle".into(),
            json!(unsafe { rd_be_i16(HORSE_PLACE + 0x0C) }),
        );
        out.insert(
            "horseRoom".into(),
            json!(unsafe { rd_u8(HORSE_PLACE + 0x17) as i8 }),
        );
        out.insert(
            "horseSpawn".into(),
            json!(unsafe { rd_u8(HORSE_PLACE + 0x16) }),
        );
        out.insert("slots".into(), Value::Array(slots));
        out.insert(
            "arrows".into(),
            json!(unsafe { rd_u8(ITEM_RECORD) }),
        );
        out.insert(
            "pachinko".into(),
            json!(unsafe { rd_u8(ITEM_RECORD + 8) }),
        );
        out.insert(
            "bombBags".into(),
            json!([
                unsafe { rd_u8(ITEM_RECORD + 1) },
                unsafe { rd_u8(ITEM_RECORD + 2) },
                unsafe { rd_u8(ITEM_RECORD + 3) }
            ]),
        );
        out.insert(
            "bottles".into(),
            json!([
                unsafe { rd_u8(ITEM_RECORD + 4) },
                unsafe { rd_u8(ITEM_RECORD + 5) },
                unsafe { rd_u8(ITEM_RECORD + 6) },
                unsafe { rd_u8(ITEM_RECORD + 7) }
            ]),
        );
        out.insert(
            "capArrows".into(),
            json!(unsafe { rd_u8(ITEM_MAX) }),
        );
        out.insert(
            "capNormalBombs".into(),
            json!(unsafe { rd_u8(ITEM_MAX + 1) }),
        );
        out.insert(
            "capWaterBombs".into(),
            json!(unsafe { rd_u8(ITEM_MAX + 2) }),
        );
        out.insert(
            "capBomblings".into(),
            json!(unsafe { rd_u8(ITEM_MAX + 3) }),
        );
        out.insert(
            "starMs".into(),
            json!((unsafe { rd_be_u32(MINIGAME + 4) }).min(i32::MAX as u32) as i64),
        );
        out.insert(
            "raceMs".into(),
            json!((unsafe { rd_be_u32(MINIGAME + 0x0C) }).min(i32::MAX as u32) as i64),
        );
        out.insert(
            "balloonScore".into(),
            json!((unsafe { rd_be_u32(MINIGAME + 8) }).min(i32::MAX as u32) as i64),
        );
        out.insert(
            "vibration".into(),
            json!(unsafe { rd_u8(CONFIG + 3) } != 0),
        );
        out.insert(
            "targetType".into(),
            json!(unsafe { rd_u8(CONFIG + 2) }),
        );
        out.insert("soundMode".into(), json!(unsafe { rd_u8(CONFIG + 1) }));
        out.insert(
            "poeSouls".into(),
            json!(unsafe { rd_u8(COLLECT + 0x0C) }),
        );
        out.insert("swords".into(), Value::Array(group(&SWORDS)));
        out.insert("shields".into(), Value::Array(group(&SHIELDS)));
        out.insert("smells".into(), Value::Array(group(&SMELLS)));
        out.insert(
            "clothingOwned".into(),
            json!([
                unsafe { is_item_first_bit(ITEM_WEAR_CASUAL) },
                unsafe { is_collect(0, 0) },
                unsafe { is_item_first_bit(ITEM_WEAR_ZORA) },
                unsafe { is_item_first_bit(ITEM_ARMOR) }
            ]),
        );
        out.insert(
            "fusedShadows".into(),
            json!([
                unsafe { rd_u8(COLLECT + 9) } & 1 != 0,
                unsafe { rd_u8(COLLECT + 9) } & 2 != 0,
                unsafe { rd_u8(COLLECT + 9) } & 4 != 0
            ]),
        );
        out.insert(
            "mirrorShards".into(),
            json!([
                unsafe { rd_u8(COLLECT + 0x0A) } & 2 != 0,
                unsafe { rd_u8(COLLECT + 0x0A) } & 4 != 0,
                unsafe { rd_u8(COLLECT + 0x0A) } & 8 != 0
            ]),
        );
        out.insert(
            "hiddenSkills".into(),
            Value::Array(
                SKILL_FLAGS
                    .iter()
                    .map(|flag| json!(unsafe { is_event_bit(*flag) }))
                    .collect(),
            ),
        );
        out.insert(
            "letters".into(),
            Value::Array(
                (0..16)
                    .map(|index| json!(unsafe { is_letter_get_flag(index) }))
                    .collect(),
            ),
        );
        let return_name = unsafe { rd_fixed(RETURN_PLACE, 8) };
        let horse_name = unsafe { rd_fixed(HORSE_PLACE + 0x0E, 8) };
        out.insert("stageLabel".into(), json!(stage_label(&return_name, false)));
        out.insert(
            "horseStageLabel".into(),
            json!(stage_label(&horse_name, false)),
        );
        out.insert("bugs".into(), Value::Array(bugs));
        out.insert("fish".into(), Value::Array(fish));
        Some(Value::Object(out))
    }

    pub fn set_string(key: &str, value: &str) -> bool {
        match key {
            "playerName" => {
                unsafe { wr_fixed(PLAYER_INFO + 0x14, 17, value) };
                true
            }
            "horseName" => {
                unsafe { wr_fixed(PLAYER_INFO + 0x25, 17, value) };
                true
            }
            "horsePos" => {
                let Some((x, y, z)) = parse_vec3(value) else {
                    return false;
                };
                unsafe {
                    wr_be_f32(HORSE_PLACE, x);
                    wr_be_f32(HORSE_PLACE + 4, y);
                    wr_be_f32(HORSE_PLACE + 8, z);
                }
                true
            }
            _ => false,
        }
    }

    fn parse_vec3(value: &str) -> Option<(f32, f32, f32)> {
        let mut parts = value.split(',');
        let x: f32 = parts.next()?.trim().parse().ok()?;
        let y: f32 = parts.next()?.trim().parse().ok()?;
        let z_text = parts.next()?.trim();
        if parts.next().is_some() {
            return None;
        }
        let z: f32 = z_text.parse().ok()?;
        Some((x, y, z))
    }

    pub fn set_number(key: &str, value: i64) -> bool {
        let byte = value as u8;
        match key {
            "maxLife" => unsafe { wr_be_u16(STATUS_A, value as u16) },
            "life" => unsafe { wr_be_u16(STATUS_A + 2, value as u16) },
            "rupees" => unsafe { wr_be_u16(STATUS_A + 4, value as u16) },
            "maxOil" => unsafe { wr_be_u16(STATUS_A + 6, value as u16) },
            "oil" => unsafe { wr_be_u16(STATUS_A + 8, value as u16) },
            "equipX" => unsafe { wr_u8(STATUS_A + 0x0B, byte) },
            "equipY" => unsafe { wr_u8(STATUS_A + 0x0C, byte) },
            "comboX" => unsafe { wr_u8(STATUS_A + 0x0F, byte) },
            "comboY" => unsafe { wr_u8(STATUS_A + 0x10, byte) },
            "clothes" => unsafe { crate::bridge::ffi::dusk_editor_set_clothes(byte) },
            "sword" => unsafe { wr_u8(STATUS_A + 0x14, byte) },
            "shield" => unsafe { wr_u8(STATUS_A + 0x15, byte) },
            "scent" => unsafe { wr_u8(STATUS_A + 0x16, byte) },
            "wallet" => unsafe { wr_u8(STATUS_A + 0x19, byte) },
            "form" => unsafe { wr_u8(STATUS_A + 0x1E, byte) },
            "day" => unsafe { wr_be_u16(STATUS_B + 0x10, value as u16) },
            "hour" => {
                let (_, minute) = daytime();
                set_clock_time(value, minute);
            }
            "minute" => {
                let (hour, _) = daytime();
                set_clock_time(hour, value);
            }
            "transformLevel" => unsafe {
                wr_u8(STATUS_B + 0x08, ((1u32.wrapping_shl(value as u32)).wrapping_sub(1)) as u8)
            },
            "twilightClear" => unsafe {
                wr_u8(STATUS_B + 0x09, ((1u32.wrapping_shl(value as u32)).wrapping_sub(1)) as u8)
            },
            "roomNo" => unsafe { wr_u8(RETURN_PLACE + 9, byte) },
            "spawnId" => unsafe { wr_u8(RETURN_PLACE + 8, byte) },
            "horseAngle" => unsafe { wr_be_i16(HORSE_PLACE + 0x0C, value as i16) },
            "horseRoom" => unsafe { wr_u8(HORSE_PLACE + 0x17, byte) },
            "horseSpawn" => unsafe { wr_u8(HORSE_PLACE + 0x16, byte) },
            "arrows" => unsafe { wr_u8(ITEM_RECORD, byte) },
            "pachinko" => unsafe { wr_u8(ITEM_RECORD + 8, byte) },
            "capArrows" => unsafe { wr_u8(ITEM_MAX, byte) },
            "capNormalBombs" => unsafe { wr_u8(ITEM_MAX + 1, byte) },
            "capWaterBombs" => unsafe { wr_u8(ITEM_MAX + 2, byte) },
            "capBomblings" => unsafe { wr_u8(ITEM_MAX + 3, byte) },
            "starMs" => unsafe { wr_be_u32(MINIGAME + 4, value.max(0) as u32) },
            "raceMs" => unsafe { wr_be_u32(MINIGAME + 0x0C, value.max(0) as u32) },
            "balloonScore" => unsafe { wr_be_u32(MINIGAME + 8, value.max(0) as u32) },
            "targetType" => unsafe { wr_u8(CONFIG + 2, byte) },
            "soundMode" => unsafe { wr_u8(CONFIG + 1, byte) },
            "poeSouls" => unsafe { wr_u8(COLLECT + 0x0C, value.clamp(0, 60) as u8) },
            "maxLifeHearts" => {
                let max_life = value.clamp(15, 100);
                unsafe {
                    wr_be_u16(STATUS_A, max_life as u8 as u16);
                    let max_health = (rd_be_u16(STATUS_A) / 5) * 4;
                    if rd_be_u16(STATUS_A + 2) > max_health {
                        wr_be_u16(STATUS_A + 2, max_health);
                    }
                }
            }
            "maxLifePreset3" => unsafe {
                wr_be_u16(STATUS_A, 15);
                wr_be_u16(STATUS_A + 2, 12);
            },
            "maxLifePreset20" => unsafe {
                wr_be_u16(STATUS_A, 100);
                wr_be_u16(STATUS_A + 2, 80);
            },
            "__slotDefaults" => {
                for slot in 0..24i32 {
                    let item = SLOT_DEFAULTS
                        .iter()
                        .find(|(default_slot, _)| *default_slot == slot)
                        .map(|(_, item)| *item)
                        .unwrap_or(ITEM_NONE);
                    unsafe { set_item(slot, item) };
                }
            }
            "__slotClear" => {
                for slot in 0..24i32 {
                    unsafe { set_item(slot, ITEM_NONE) };
                }
            }
            _ => {
                if let Some(rest) = key.strip_prefix("slotDefault") {
                    let Ok(slot) = rest.parse::<i32>() else {
                        return false;
                    };
                    if !(0..24).contains(&slot) {
                        return false;
                    }
                    let item = SLOT_DEFAULTS
                        .iter()
                        .find(|(default_slot, _)| *default_slot == slot)
                        .map(|(_, item)| *item)
                        .unwrap_or(ITEM_NONE);
                    unsafe { set_item(slot, item) };
                } else if let Some(rest) = key.strip_prefix("slot") {
                    let Ok(slot) = rest.parse::<i32>() else {
                        return false;
                    };
                    if !(0..24).contains(&slot) {
                        return false;
                    }
                    unsafe { set_item(slot, byte) };
                } else if let Some(rest) = key.strip_prefix("bombBag") {
                    let Ok(bag) = rest.parse::<usize>() else {
                        return false;
                    };
                    if bag >= 3 {
                        return false;
                    }
                    unsafe { wr_u8(ITEM_RECORD + 1 + bag, byte) };
                } else if let Some(rest) = key.strip_prefix("bottle") {
                    let Ok(bottle) = rest.parse::<usize>() else {
                        return false;
                    };
                    if bottle >= 4 {
                        return false;
                    }
                    unsafe { wr_u8(ITEM_RECORD + 4 + bottle, byte) };
                } else if let Some(rest) = key.strip_prefix("fishCaught") {
                    const FISH_INDEX: [usize; 6] = [3, 5, 4, 0, 2, 1];
                    let Ok(species) = rest.parse::<usize>() else {
                        return false;
                    };
                    let Some(index) = FISH_INDEX.get(species) else {
                        return false;
                    };
                    unsafe { wr_be_u16(FISHING + index * 2, value.clamp(0, 999) as u16) };
                } else if let Some(rest) = key.strip_prefix("fishBiggest") {
                    const FISH_INDEX: [usize; 6] = [3, 5, 4, 0, 2, 1];
                    let Ok(species) = rest.parse::<usize>() else {
                        return false;
                    };
                    let Some(index) = FISH_INDEX.get(species) else {
                        return false;
                    };
                    unsafe { wr_u8(FISHING + 0x20 + index, value.clamp(0, 255) as u8) };
                } else {
                    return false;
                }
            }
        }
        true
    }

    pub fn set_bool(key: &str, value: bool) -> bool {
        if key == "vibration" {
            unsafe { wr_u8(CONFIG + 3, value as u8) };
            return true;
        }
        false
    }

    pub fn toggle_group(group: &str, index: i32, on: bool) -> bool {
        unsafe {
            match group {
                "swords" if (0..4).contains(&index) => {
                    set_item_first_bit(SWORDS[index as usize], on)
                }
                "shields" if (0..3).contains(&index) => {
                    set_item_first_bit(SHIELDS[index as usize], on)
                }
                "clothing" if (0..4).contains(&index) => match index {
                    0 => set_item_first_bit(ITEM_WEAR_CASUAL, on),
                    1 => set_collect(0, 0, on),
                    2 => set_item_first_bit(ITEM_WEAR_ZORA, on),
                    _ => set_item_first_bit(ITEM_ARMOR, on),
                },
                "fused" if (0..3).contains(&index) => {
                    set_collect_crystal(index as u8, on);
                }
                "mirrors" if (1..=3).contains(&index) => {
                    set_collect_mirror(index as u8, on);
                }
                "skills" if (0..7).contains(&index) => {
                    set_event_bit(SKILL_FLAGS[index as usize], on)
                }
                "letters" if (0..16).contains(&index) => {
                    set_letter_get_flag(index as usize, on)
                }
                _ => return false,
            }
        }
        true
    }

    unsafe fn set_collect_crystal(item: u8, owned: bool) {
        let off = COLLECT + 9;
        let mut value = unsafe { rd_u8(off) };
        if owned {
            value |= 1u8 << item;
        } else {
            value &= !(1u8 << item);
        }
        unsafe { wr_u8(off, value) };
    }

    unsafe fn set_collect_mirror(item: u8, owned: bool) {
        let off = COLLECT + 0x0A;
        let mut value = unsafe { rd_u8(off) };
        if owned {
            value |= 1u8 << item;
        } else {
            value &= !(1u8 << item);
        }
        unsafe { wr_u8(off, value) };
    }

    pub fn item_bit(item_id: i32, on: bool) -> bool {
        if !(0..=253).contains(&item_id) {
            return false;
        }
        unsafe { set_item_first_bit(item_id as u8, on) };
        true
    }

    pub fn items_all(owned: bool) {
        for (id, name, _) in ITEMS.iter().filter(|(id, name, _)| can_edit(*id, name)) {
            unsafe { set_item_first_bit(*id, owned) };
        }
    }

    pub fn bug_toggle(species: i32, field: i32, on: bool) -> bool {
        if !(0..12).contains(&species) || !(0..4).contains(&field) {
            return false;
        }
        let (_, male_item, female_item, male_flag, female_flag) = BUGS[species as usize];
        unsafe {
            match field {
                0 => set_item_first_bit(male_item, on),
                1 => set_item_first_bit(female_item, on),
                2 => set_event_bit(male_flag, on),
                _ => set_event_bit(female_flag, on),
            }
        }
        true
    }
}

#[cfg(feature = "real-core")]
pub use imp::{bug_toggle, item_bit, items_all, set_bool, set_number, set_string, snapshot, toggle_group};
