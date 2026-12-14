use std::env;
use std::fs;
use std::path::PathBuf;

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const LANG_EN_US: u32 = 0x0409;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/app.ico");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico_path = manifest_dir.join("assets").join("app.ico");
    let ico_bytes = fs::read(&ico_path).expect("failed to read assets/app.ico");

    let coff_bytes = build_icon_coff_x64(&ico_bytes);

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let obj_path = out_dir.join("app_icon_rsrc.o");
    fs::write(&obj_path, coff_bytes).expect("failed to write app_icon_rsrc.o");

    println!("cargo:rustc-link-arg-bins={}", obj_path.display());
}

struct IconEntry<'a> {
    width: u8,
    height: u8,
    color_count: u8,
    reserved: u8,
    planes: u16,
    bit_count: u16,
    payload: &'a [u8],
}

fn parse_ico(ico: &[u8]) -> Vec<IconEntry<'_>> {
    assert!(ico.len() >= 6, "ICO file too short");
    let res = u16::from_le_bytes([ico[0], ico[1]]);
    let ty = u16::from_le_bytes([ico[2], ico[3]]);
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    assert_eq!(res, 0, "Invalid ICO reserved field");
    assert_eq!(ty, 1, "Not a Windows ICO resource");
    assert!(count > 0, "ICO contains zero images");
    assert!(ico.len() >= 6 + count * 16, "Truncated ICO directory");

    let mut entries = Vec::with_capacity(count);
    for i in 0..count {
        let off = 6 + i * 16;
        let bytes_in_res =
            u32::from_le_bytes([ico[off + 8], ico[off + 9], ico[off + 10], ico[off + 11]]) as usize;
        let img_off =
            u32::from_le_bytes([ico[off + 12], ico[off + 13], ico[off + 14], ico[off + 15]])
                as usize;
        assert!(
            img_off + bytes_in_res <= ico.len(),
            "ICO image payload out of bounds"
        );
        entries.push(IconEntry {
            width: ico[off],
            height: ico[off + 1],
            color_count: ico[off + 2],
            reserved: ico[off + 3],
            planes: u16::from_le_bytes([ico[off + 4], ico[off + 5]]),
            bit_count: u16::from_le_bytes([ico[off + 6], ico[off + 7]]),
            payload: &ico[img_off..img_off + bytes_in_res],
        });
    }
    entries
}

fn build_group_icon_blob(entries: &[IconEntry<'_>]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(6 + entries.len() * 14);
    buf.extend_from_slice(&0u16.to_le_bytes()); // Reserved
    buf.extend_from_slice(&1u16.to_le_bytes()); // Type = 1 (ICON)
    buf.extend_from_slice(&(entries.len() as u16).to_le_bytes());

    for (idx, e) in entries.iter().enumerate() {
        buf.push(e.width);
        buf.push(e.height);
        buf.push(e.color_count);
        buf.push(e.reserved);
        buf.extend_from_slice(&e.planes.to_le_bytes());
        buf.extend_from_slice(&e.bit_count.to_le_bytes());
        buf.extend_from_slice(&(e.payload.len() as u32).to_le_bytes());
        buf.extend_from_slice(&((idx + 1) as u16).to_le_bytes());
    }
    buf
}

fn push_dir(buf: &mut Vec<u8>, entries: &[(u32, u32)]) {
    // IMAGE_RESOURCE_DIRECTORY (16 bytes)
    buf.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    buf.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
    buf.extend_from_slice(&0u16.to_le_bytes()); // MajorVersion
    buf.extend_from_slice(&0u16.to_le_bytes()); // MinorVersion
    buf.extend_from_slice(&0u16.to_le_bytes()); // NumberOfNamedEntries
    buf.extend_from_slice(&(entries.len() as u16).to_le_bytes()); // NumberOfIdEntries
    for &(id, offset) in entries {
        buf.extend_from_slice(&id.to_le_bytes());
        buf.extend_from_slice(&offset.to_le_bytes());
    }
}

fn align4(buf: &mut Vec<u8>) {
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
}

/// Builds a minimal valid x86-64 COFF object containing `.rsrc` (`RT_ICON` + `RT_GROUP_ICON`)
/// and `IMAGE_REL_AMD64_ADDR32NB` relocations so GNU ld / lld link the icon into the PE.
fn build_icon_coff_x64(ico_bytes: &[u8]) -> Vec<u8> {
    let entries = parse_ico(ico_bytes);
    let n = entries.len();
    let group_blob = build_group_icon_blob(&entries);

    // Compute exact byte layout inside `.rsrc`
    let root_dir_off = 0u32;
    let root_dir_len = 16 + 2 * 8; // 2 types: RT_ICON (3), RT_GROUP_ICON (14)

    let icon_id_dir_off = root_dir_off + root_dir_len;
    let icon_id_dir_len = 16 + (n as u32) * 8;

    let grp_id_dir_off = icon_id_dir_off + icon_id_dir_len;
    let grp_id_dir_len = 16 + 8;

    let lang_dirs_off = grp_id_dir_off + grp_id_dir_len;
    let lang_dir_len = 16 + 8;
    let total_resources = n + 1;
    let data_entries_off = lang_dirs_off + (total_resources as u32) * lang_dir_len;
    let payloads_off = data_entries_off + (total_resources as u32) * 16;

    let mut rsrc = Vec::new();

    // 1. Root directory (Types sorted: 3, 14)
    push_dir(
        &mut rsrc,
        &[
            (RT_ICON, 0x8000_0000 | icon_id_dir_off),
            (RT_GROUP_ICON, 0x8000_0000 | grp_id_dir_off),
        ],
    );

    // 2. RT_ICON ID directory (1..=N)
    let mut icon_id_entries = Vec::with_capacity(n);
    for i in 0..n {
        let lang_off = lang_dirs_off + (i as u32) * lang_dir_len;
        icon_id_entries.push(((i + 1) as u32, 0x8000_0000 | lang_off));
    }
    push_dir(&mut rsrc, &icon_id_entries);

    // 3. RT_GROUP_ICON ID directory (ID = 1)
    let grp_lang_off = lang_dirs_off + (n as u32) * lang_dir_len;
    push_dir(&mut rsrc, &[(1, 0x8000_0000 | grp_lang_off)]);

    // 4. Language directories (LANG_EN_US)
    for i in 0..total_resources {
        let data_entry_off = data_entries_off + (i as u32) * 16;
        push_dir(&mut rsrc, &[(LANG_EN_US, data_entry_off)]);
    }

    assert_eq!(rsrc.len() as u32, data_entries_off);

    // Precompute aligned payload offsets relative to `.rsrc` start
    let mut payload_cursor = payloads_off;
    let mut payload_offsets = Vec::with_capacity(total_resources);
    for e in &entries {
        payload_offsets.push((payload_cursor, e.payload.len() as u32));
        payload_cursor += e.payload.len() as u32;
        payload_cursor = (payload_cursor + 3) & !3;
    }
    payload_offsets.push((payload_cursor, group_blob.len() as u32));

    // 5. IMAGE_RESOURCE_DATA_ENTRY list + collect relocation offsets
    let mut reloc_offsets = Vec::with_capacity(total_resources);
    for &(off_in_rsrc, sz) in &payload_offsets {
        reloc_offsets.push(rsrc.len() as u32);
        rsrc.extend_from_slice(&off_in_rsrc.to_le_bytes()); // Relocated via ADDR32NB
        rsrc.extend_from_slice(&sz.to_le_bytes());
        rsrc.extend_from_slice(&0u32.to_le_bytes()); // CodePage
        rsrc.extend_from_slice(&0u32.to_le_bytes()); // Reserved
    }

    // 6. Resource payloads
    for e in &entries {
        rsrc.extend_from_slice(e.payload);
        align4(&mut rsrc);
    }
    rsrc.extend_from_slice(&group_blob);
    align4(&mut rsrc);

    // Assemble x86-64 COFF object file
    let ptr_raw_data = 20u32 + 40u32;
    let ptr_relocs = ptr_raw_data + (rsrc.len() as u32);
    let ptr_symtab = ptr_relocs + ((reloc_offsets.len() as u32) * 10);

    let mut coff = Vec::with_capacity((ptr_symtab as usize) + 22);

    // IMAGE_FILE_HEADER (20 bytes)
    coff.extend_from_slice(&0x8664u16.to_le_bytes()); // IMAGE_FILE_MACHINE_AMD64
    coff.extend_from_slice(&1u16.to_le_bytes()); // NumberOfSections
    coff.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
    coff.extend_from_slice(&ptr_symtab.to_le_bytes()); // PointerToSymbolTable
    coff.extend_from_slice(&1u32.to_le_bytes()); // NumberOfSymbols
    coff.extend_from_slice(&0u16.to_le_bytes()); // SizeOfOptionalHeader
    coff.extend_from_slice(&0u16.to_le_bytes()); // Characteristics

    // IMAGE_SECTION_HEADER ".rsrc" (40 bytes)
    coff.extend_from_slice(b".rsrc\0\0\0");
    coff.extend_from_slice(&0u32.to_le_bytes()); // VirtualSize
    coff.extend_from_slice(&0u32.to_le_bytes()); // VirtualAddress
    coff.extend_from_slice(&(rsrc.len() as u32).to_le_bytes()); // SizeOfRawData
    coff.extend_from_slice(&ptr_raw_data.to_le_bytes()); // PointerToRawData
    coff.extend_from_slice(&ptr_relocs.to_le_bytes()); // PointerToRelocations
    coff.extend_from_slice(&0u32.to_le_bytes()); // PointerToLinenumbers
    coff.extend_from_slice(&(reloc_offsets.len() as u16).to_le_bytes()); // NumberOfRelocations
    coff.extend_from_slice(&0u16.to_le_bytes()); // NumberOfLinenumbers
    coff.extend_from_slice(&0x4000_0040u32.to_le_bytes()); // INITIALIZED_DATA | MEM_READ

    // Section data
    coff.extend_from_slice(&rsrc);

    // Relocations: IMAGE_REL_AMD64_ADDR32NB (type = 3)
    for r_off in reloc_offsets {
        coff.extend_from_slice(&r_off.to_le_bytes());
        coff.extend_from_slice(&0u32.to_le_bytes()); // Symbol index 0 (".rsrc")
        coff.extend_from_slice(&3u16.to_le_bytes()); // IMAGE_REL_AMD64_ADDR32NB
    }

    // Symbol table: 1 symbol ".rsrc" (18 bytes)
    coff.extend_from_slice(b".rsrc\0\0\0");
    coff.extend_from_slice(&0u32.to_le_bytes()); // Value
    coff.extend_from_slice(&1u16.to_le_bytes()); // SectionNumber (1-based)
    coff.extend_from_slice(&0u16.to_le_bytes()); // Type
    coff.push(3u8); // IMAGE_SYM_CLASS_STATIC
    coff.push(0u8); // NumberOfAuxSymbols

    // Empty string table (4 bytes)
    coff.extend_from_slice(&4u32.to_le_bytes());

    coff
}
