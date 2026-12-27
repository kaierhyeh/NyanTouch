use std::env;
use std::fs;
use std::path::PathBuf;

/// Pure-Rust Windows x86_64 COFF `.rsrc` icon embedder (zero `windres` or external crates!).
/// Reads `assets/nyantouch.ico` and compiles an AMD64 COFF object file containing `RT_ICON` (3)
/// and `RT_GROUP_ICON` (14) resources, linked directly into `NyanTouch.exe`.
fn main() {
    println!("cargo:rerun-if-changed=assets/nyantouch.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("x86_64")
    {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico_path = manifest_dir.join("assets").join("nyantouch.ico");
    let Ok(ico_bytes) = fs::read(&ico_path) else {
        println!("cargo:warning=assets/nyantouch.ico not found; skipping exe icon embedding");
        return;
    };

    let obj_bytes = build_icon_coff_x64(&ico_bytes).expect("Failed to parse assets/nyantouch.ico");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let obj_path = out_dir.join("nyantouch_icon.o");
    fs::write(&obj_path, &obj_bytes).expect("Failed to write nyantouch_icon.o");

    println!("cargo:rustc-link-arg={}", obj_path.display());
}

fn read_u16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

fn read_u32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn push_dir_header(buf: &mut Vec<u8>, id_count: u16) {
    buf.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    buf.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
    buf.extend_from_slice(&0u16.to_le_bytes()); // MajorVersion
    buf.extend_from_slice(&0u16.to_le_bytes()); // MinorVersion
    buf.extend_from_slice(&0u16.to_le_bytes()); // NumberOfNamedEntries
    buf.extend_from_slice(&id_count.to_le_bytes()); // NumberOfIdEntries
}

fn push_dir_entry(buf: &mut Vec<u8>, id: u32, offset_or_subdir: u32) {
    buf.extend_from_slice(&id.to_le_bytes());
    buf.extend_from_slice(&offset_or_subdir.to_le_bytes());
}

fn build_icon_coff_x64(ico: &[u8]) -> Result<Vec<u8>, &'static str> {
    if ico.len() < 6 {
        return Err("ICO file too small");
    }
    let reserved = read_u16(ico, 0);
    let icon_type = read_u16(ico, 2);
    let count = read_u16(ico, 4) as usize;
    if reserved != 0 || icon_type != 1 || count == 0 || ico.len() < 6 + count * 16 {
        return Err("Invalid ICO header");
    }

    // Extract image payloads + build RT_GROUP_ICON directory payload
    let mut payloads: Vec<Vec<u8>> = Vec::with_capacity(count + 1);
    let mut grp = Vec::with_capacity(6 + count * 14);
    grp.extend_from_slice(&0u16.to_le_bytes());
    grp.extend_from_slice(&1u16.to_le_bytes());
    grp.extend_from_slice(&(count as u16).to_le_bytes());

    for i in 0..count {
        let e = 6 + i * 16;
        let width = ico[e];
        let height = ico[e + 1];
        let color_count = ico[e + 2];
        let res = ico[e + 3];
        let planes = read_u16(ico, e + 4);
        let bit_count = read_u16(ico, e + 6);
        let bytes_in_res = read_u32(ico, e + 8) as usize;
        let img_off = read_u32(ico, e + 12) as usize;
        let end_off = img_off
            .checked_add(bytes_in_res)
            .ok_or("ICO entry offset overflow")?;
        if end_off > ico.len() {
            return Err("ICO entry out of bounds");
        }
        payloads.push(ico[img_off..end_off].to_vec());

        // GRPICONDIRENTRY (14 bytes)
        grp.push(width);
        grp.push(height);
        grp.push(color_count);
        grp.push(res);
        grp.extend_from_slice(&planes.to_le_bytes());
        grp.extend_from_slice(&bit_count.to_le_bytes());
        grp.extend_from_slice(&(bytes_in_res as u32).to_le_bytes());
        grp.extend_from_slice(&((i + 1) as u16).to_le_bytes()); // RT_ICON id = 1..=N
    }
    payloads.push(grp); // Last payload is RT_GROUP_ICON (id = 1)

    // Precompute deterministic layout offsets inside `.rsrc`
    let total_items = count + 1;
    let root_size = 16 + 2 * 8;
    let dir_rt_icon_off = root_size;
    let dir_rt_icon_size = 16 + count * 8;
    let dir_rt_group_off = dir_rt_icon_off + dir_rt_icon_size;
    let dir_rt_group_size = 16 + 8;

    let lang_dirs_off = dir_rt_group_off + dir_rt_group_size;
    let lang_dir_size = 16 + 8; // 24 bytes each
    let data_entries_off = lang_dirs_off + total_items * lang_dir_size;
    let mut cur_payload_off = data_entries_off + total_items * 16;

    let mut payload_offsets = Vec::with_capacity(total_items);
    for p in &payloads {
        while cur_payload_off % 4 != 0 {
            cur_payload_off += 1;
        }
        payload_offsets.push(cur_payload_off as u32);
        cur_payload_off += p.len();
    }

    // Emit `.rsrc` bytes
    let mut rsrc = Vec::with_capacity(cur_payload_off);
    const SUBDIR: u32 = 0x8000_0000;

    // Level 1: Root Directory (ID 3 = RT_ICON, ID 14 = RT_GROUP_ICON)
    push_dir_header(&mut rsrc, 2);
    push_dir_entry(&mut rsrc, 3, SUBDIR | dir_rt_icon_off as u32);
    push_dir_entry(&mut rsrc, 14, SUBDIR | dir_rt_group_off as u32);

    // Level 2a: RT_ICON entries (ID 1..=count)
    debug_assert_eq!(rsrc.len(), dir_rt_icon_off);
    push_dir_header(&mut rsrc, count as u16);
    for i in 0..count {
        let lang_off = lang_dirs_off + i * lang_dir_size;
        push_dir_entry(&mut rsrc, (i + 1) as u32, SUBDIR | lang_off as u32);
    }

    // Level 2b: RT_GROUP_ICON entry (ID 1)
    debug_assert_eq!(rsrc.len(), dir_rt_group_off);
    push_dir_header(&mut rsrc, 1);
    let grp_lang_off = lang_dirs_off + count * lang_dir_size;
    push_dir_entry(&mut rsrc, 1, SUBDIR | grp_lang_off as u32);

    // Level 3: Language directories (0x0409 en-US) -> IMAGE_RESOURCE_DATA_ENTRY
    debug_assert_eq!(rsrc.len(), lang_dirs_off);
    for i in 0..total_items {
        push_dir_header(&mut rsrc, 1);
        let de_off = data_entries_off + i * 16;
        push_dir_entry(&mut rsrc, 0x0409, de_off as u32);
    }

    // Data entries + relocation targets
    debug_assert_eq!(rsrc.len(), data_entries_off);
    let mut reloc_vaddrs = Vec::with_capacity(total_items);
    for i in 0..total_items {
        reloc_vaddrs.push(rsrc.len() as u32);
        rsrc.extend_from_slice(&payload_offsets[i].to_le_bytes()); // relocated via ADDR32NB
        rsrc.extend_from_slice(&(payloads[i].len() as u32).to_le_bytes());
        rsrc.extend_from_slice(&0u32.to_le_bytes()); // CodePage
        rsrc.extend_from_slice(&0u32.to_le_bytes()); // Reserved
    }

    // Payloads (4-byte aligned)
    for (i, p) in payloads.iter().enumerate() {
        while rsrc.len() < payload_offsets[i] as usize {
            rsrc.push(0);
        }
        rsrc.extend_from_slice(p);
    }
    while rsrc.len() % 4 != 0 {
        rsrc.push(0);
    }

    // Wrap into minimal valid AMD64 COFF object file
    let raw_data_off = 20u32 + 40u32;
    let reloc_off = raw_data_off + rsrc.len() as u32;
    let symtab_off = reloc_off + (reloc_vaddrs.len() as u32) * 10;

    let mut coff = Vec::with_capacity(symtab_off as usize + 18 + 4);

    // COFF File Header (20 bytes)
    coff.extend_from_slice(&0x8664u16.to_le_bytes()); // IMAGE_FILE_MACHINE_AMD64
    coff.extend_from_slice(&1u16.to_le_bytes()); // NumberOfSections
    coff.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
    coff.extend_from_slice(&symtab_off.to_le_bytes()); // PointerToSymbolTable
    coff.extend_from_slice(&1u32.to_le_bytes()); // NumberOfSymbols
    coff.extend_from_slice(&0u16.to_le_bytes()); // SizeOfOptionalHeader
    coff.extend_from_slice(&0u16.to_le_bytes()); // Characteristics

    // Section Header `.rsrc` (40 bytes)
    coff.extend_from_slice(b".rsrc\0\0\0");
    coff.extend_from_slice(&0u32.to_le_bytes()); // VirtualSize
    coff.extend_from_slice(&0u32.to_le_bytes()); // VirtualAddress
    coff.extend_from_slice(&(rsrc.len() as u32).to_le_bytes()); // SizeOfRawData
    coff.extend_from_slice(&raw_data_off.to_le_bytes()); // PointerToRawData
    coff.extend_from_slice(&reloc_off.to_le_bytes()); // PointerToRelocations
    coff.extend_from_slice(&0u32.to_le_bytes()); // PointerToLinenumbers
    coff.extend_from_slice(&(reloc_vaddrs.len() as u16).to_le_bytes()); // NumberOfRelocations
    coff.extend_from_slice(&0u16.to_le_bytes()); // NumberOfLinenumbers
    coff.extend_from_slice(&0x4000_0040u32.to_le_bytes()); // CNT_INITIALIZED_DATA | MEM_READ

    // `.rsrc` raw bytes
    coff.extend_from_slice(&rsrc);

    // Relocations (`IMAGE_REL_AMD64_ADDR32NB` = 0x0003 against symbol 0 = `.rsrc`)
    for vaddr in reloc_vaddrs {
        coff.extend_from_slice(&vaddr.to_le_bytes());
        coff.extend_from_slice(&0u32.to_le_bytes()); // SymbolTableIndex = 0
        coff.extend_from_slice(&0x0003u16.to_le_bytes()); // IMAGE_REL_AMD64_ADDR32NB
    }

    // Symbol Table (1 static section symbol for `.rsrc`)
    coff.extend_from_slice(b".rsrc\0\0\0");
    coff.extend_from_slice(&0u32.to_le_bytes()); // Value
    coff.extend_from_slice(&1i16.to_le_bytes()); // SectionNumber (1-based)
    coff.extend_from_slice(&0u16.to_le_bytes()); // Type
    coff.push(3u8); // IMAGE_SYM_CLASS_STATIC
    coff.push(0u8); // NumberOfAuxSymbols

    // Empty String Table (4-byte size field = 4)
    coff.extend_from_slice(&4u32.to_le_bytes());

    Ok(coff)
}
