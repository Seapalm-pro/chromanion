use std::env;
use std::fs;
use std::path::PathBuf;

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const APP_ICON_ID: u16 = 1;

fn main() {
    println!("cargo:rerun-if-changed=assets/chromanion.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // shortcut: MSVC link.exe / lld-link accepts .res directly; GNU ld would need windres.
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }

    let ico = fs::read("assets/chromanion.ico").expect("failed to read assets/chromanion.ico");
    let res = build_icon_res(&ico);

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR not set"));
    let res_path = out_dir.join("chromanion-icon.res");
    fs::write(&res_path, res).expect("failed to write chromanion-icon.res");

    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}

fn build_icon_res(ico: &[u8]) -> Vec<u8> {
    assert!(ico.len() >= 6, "chromanion.ico is truncated");
    let reserved = u16::from_le_bytes([ico[0], ico[1]]);
    let res_type = u16::from_le_bytes([ico[2], ico[3]]);
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    assert!(reserved == 0 && res_type == 1 && count > 0, "invalid ICO header");

    let dir_end = 6 + usize::from(count) * 16;
    assert!(ico.len() >= dir_end, "chromanion.ico directory is truncated");

    let mut res = Vec::with_capacity(ico.len() + 512);
    // Empty 32-byte header required by the 32-bit Windows .res format.
    append_res_record(&mut res, 0, 0, 0, &[]);

    let mut group = Vec::with_capacity(6 + usize::from(count) * 14);
    group.extend_from_slice(&ico[0..6]);

    for idx in 0..usize::from(count) {
        let entry = &ico[6 + idx * 16..6 + (idx + 1) * 16];
        let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        let end = offset.checked_add(size).expect("ICO entry overflow");
        assert!(end <= ico.len(), "ICO entry {idx} out of bounds");

        let icon_id = u16::try_from(idx + 1).expect("too many ICO entries");
        append_res_record(&mut res, RT_ICON, icon_id, 0x1030, &ico[offset..end]);

        group.extend_from_slice(&entry[0..12]);
        group.extend_from_slice(&icon_id.to_le_bytes());
    }

    append_res_record(&mut res, RT_GROUP_ICON, APP_ICON_ID, 0x1030, &group);
    res
}

fn append_res_record(buf: &mut Vec<u8>, res_type: u16, res_id: u16, mem_flags: u16, data: &[u8]) {
    let data_size = u32::try_from(data.len()).expect("resource too large");
    buf.extend_from_slice(&data_size.to_le_bytes());
    buf.extend_from_slice(&32u32.to_le_bytes()); // HeaderSize (numeric type + numeric name)
    buf.extend_from_slice(&0xFFFFu16.to_le_bytes());
    buf.extend_from_slice(&res_type.to_le_bytes());
    buf.extend_from_slice(&0xFFFFu16.to_le_bytes());
    buf.extend_from_slice(&res_id.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    buf.extend_from_slice(&mem_flags.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes()); // LanguageId (LANG_NEUTRAL)
    buf.extend_from_slice(&0u32.to_le_bytes()); // Version
    buf.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    buf.extend_from_slice(data);
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}
