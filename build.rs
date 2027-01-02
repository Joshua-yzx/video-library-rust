//! 构建脚本：把 assets/app.ico 与版本信息打包成 Windows 资源节（.rsrc），
//! 以 COFF 目标文件的形式交给链接器，使 exe 在资源管理器/任务栏显示应用图标。
//!
//! 不依赖 windres / rc.exe：直接按 PE 资源目录规范生成 .rsrc 节镜像，
//! 并为每个 IMAGE_RESOURCE_DATA_ENTRY.OffsetToData 生成 ADDR32NB 重定位，
//! 由链接器填入最终 RVA。非 Windows 目标自动跳过。

use std::env;
use std::fs;
use std::path::PathBuf;

const LANG_ICON: u32 = 0x0409;
const LANG_VER: u32 = 0x0804;

const FILE_DESCRIPTION: &str = "视频库 · 本地视频管理服务";
const PRODUCT_NAME: &str = "视频库";

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=build.rs");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let (machine, reloc_addr32nb): (u16, u16) = match target_arch.as_str() {
        "x86_64" => (0x8664, 3),  // IMAGE_REL_AMD64_ADDR32NB
        "x86" => (0x014c, 7),     // IMAGE_REL_I386_DIR32NB
        "aarch64" => (0xaa64, 2), // IMAGE_REL_ARM64_ADDR32NB
        _ => return,
    };

    let ico = fs::read("assets/app.ico").expect("读取 assets/app.ico 失败");
    let entries = parse_ico(&ico);
    if entries.is_empty() {
        return;
    }

    let ver = build_version_info();
    let (rsrc, relocs) = build_rsrc(&entries, &ver);
    let obj = build_coff(&rsrc, &relocs, machine, reloc_addr32nb);

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let obj_path = out_dir.join("app_icon_res.o");
    fs::write(&obj_path, &obj).expect("写入资源目标文件失败");
    println!("cargo:rustc-link-arg={}", obj_path.display());
}

// ---------------------------------------------------------------- ICO 解析

struct IcoEntry {
    w: u8,
    h: u8,
    bit_count: u16,
    data: Vec<u8>,
}

fn parse_ico(ico: &[u8]) -> Vec<IcoEntry> {
    if ico.len() < 6 {
        return vec![];
    }
    let count = u16::from_le_bytes([ico[4], 5]) as usize;
    let mut out = Vec::new();
    for i in 0..count {
        let off = 6 + i * 16;
        if off + 16 > ico.len() {
            break;
        }
        let e = &ico[off..off + 16];
        let size = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
        let data_off = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
        if data_off + size > ico.len() {
            break;
        }
        out.push(IcoEntry {
            w: e[0],
            h: e[1],
            bit_count: u16::from_le_bytes([e[6], e[7]]),
            data: ico[data_off..data_off + size].to_vec(),
        });
    }
    out
}

// ------------------------------------------------------------- 版本信息构建

fn wz(s: &str) -> Vec<u8> {
    let mut v: Vec<u8> = s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    v.extend_from_slice(&[0, 0]);
    v
}

fn pad4(v: &mut Vec<u8>) {
    while v.len() % 4 != 0 {
        v.push(0);
    }
}

fn ver_node(key: &str, value: &[u8], wtype: u16, children: &[u8], value_len: u16) -> Vec<u8> {
    let mut body: Vec<u8> = Vec::new();
    body.extend_from_slice(&0u16.to_le_bytes()); // wLength 占位
    body.extend_from_slice(&value_len.to_le_bytes());
    body.extend_from_slice(&wtype.to_le_bytes());
    body.extend_from_slice(&wz(key));
    pad4(&mut body);
    if !value.is_empty() {
        body.extend_from_slice(value);
        pad4(&mut body);
    }
    body.extend_from_slice(children);
    let len = body.len() as u16;
    body[0..2].copy_from_slice(&len.to_le_bytes());
    body
}

fn build_version_info() -> Vec<u8> {
    let version: (u16, u16, u16, u16) = (1, 0, 0, 0);
    let ms = ((version.0 as u32) << 16) | version.1 as u32;
    let ls = ((version.2 as u32) << 16) | version.3 as u32;

    let mut fixed = Vec::with_capacity(52);
    for x in [
        0xFEEF04BDu32,
        0x00010000,
        ms,
        ls,
        ms,
        ls,
        0x0000003F,
        0x00000000,
        0x00040004, // VOS_NT_WINDOWS32
        0x00000001, // VFT_APP
        0x00000000,
        0,
        0,
    ] {
        fixed.extend_from_slice(&x.to_le_bytes());
    }

    let file_version = format!("{}.{}.{}.{}", version.0, version.1, version.2, version.3);
    let original_filename = "视频库-Rust.exe".to_string();
    let items_src: [(&str, String); 6] = [
        ("FileDescription", FILE_DESCRIPTION.to_string()),
        ("FileVersion", file_version.clone()),
        ("InternalName", env::var("CARGO_PKG_NAME").unwrap_or_default()),
        ("OriginalFilename", original_filename),
        ("ProductName", PRODUCT_NAME.to_string()),
        ("ProductVersion", file_version.clone()),
    ];
    let mut items: Vec<u8> = Vec::new();
    for (k, v) in items_src {
        let vb = wz(&v);
        let len_chars = (vb.len() / 2) as u16;
        items.extend_from_slice(&ver_node(k, &vb, 1, &[], len_chars));
    }

    // StringTable 键：语言 + 代码页（080404b0 → zh-CN / 1200 UTF-16）
    let table_key = format!("{:04x}{:04x}", LANG_VER, 1200u16);
    let table = ver_node(&table_key, &[], 1, &items, 0);
    let sfi = ver_node("StringFileInfo", &[], 1, &table, 0);

    let mut trans = Vec::new();
    trans.extend_from_slice(&(LANG_VER as u16).to_le_bytes());
    trans.extend_from_slice(&1200u16.to_le_bytes());
    let var = ver_node("Translation", &trans, 0, &[], trans.len() as u16);
    let vfi = ver_node("VarFileInfo", &[], 1, &var, 0);

    let mut children = Vec::new();
    children.extend_from_slice(&sfi);
    pad4(&mut children);
    children.extend_from_slice(&vfi);

    ver_node("VS_VERSION_INFO", &fixed, 0, &children, fixed.len() as u16)
}

// ------------------------------------------------------------- 资源节构建

struct DataEntry {
    entry_off: usize,
    size: u32,
    reloc_off: usize,
    rva_off: usize,
    data: Vec<u8>,
}

fn build_rsrc(entries: &[IcoEntry], version_info: &[u8]) -> (Vec<u8>, Vec<(u32, u32)>) {
    // (type, id, lang, data)
    let mut res: Vec<(u32, u32, u32, Vec<u8>)> = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        res.push((3, (i + 1) as u32, LANG_ICON, e.data.clone())); // RT_ICON
    }
    // RT_GROUP_ICON
    let mut grp: Vec<u8> = Vec::new();
    grp.extend_from_slice(&0u16.to_le_bytes());
    grp.extend_from_slice(&1u16.to_le_bytes());
    grp.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for (i, e) in entries.iter().enumerate() {
        grp.push(e.w);
        grp.push(e.h);
        grp.push(0); // ColorCount
        grp.push(0); // Reserved
        grp.extend_from_slice(&1u16.to_le_bytes()); // Planes
        grp.extend_from_slice(&e.bit_count.to_le_bytes());
        grp.extend_from_slice(&(e.data.len() as u32).to_le_bytes());
        grp.extend_from_slice(&((i + 1) as u16).to_le_bytes());
    }
    res.push((14, 1, LANG_ICON, grp));
    // RT_VERSION
    res.push((16, 1, LANG_VER, version_info.to_vec()));

    let mut types: Vec<u32> = res.iter().map(|r| r.0).collect();
    types.sort_unstable();
    types.dedup();

    // 第一阶段：偏移布局
    let mut off: usize = 16 + 8 * types.len();
    let mut type_dirs: Vec<(u32, usize, Vec<u32>)> = Vec::new();
    for &t in &types {
        let mut ids: Vec<u32> = res.iter().filter(|r| r.0 == t).map(|r| r.1).collect();
        ids.sort_unstable();
        ids.dedup();
        type_dirs.push((t, off, ids.clone()));
        off += 16 + 8 * ids.len();
    }
    let mut lang_dirs: Vec<((u32, u32), usize, Vec<(u32, usize)>)> = Vec::new();
    for (t, _, ids) in &type_dirs {
        for &i in ids {
            let langs: Vec<(u32, usize)> = res
                .iter()
                .enumerate()
                .filter(|(_, r)| r.0 == *t && r.1 == i)
                .map(|(idx, r)| (r.2, idx))
                .collect();
            lang_dirs.push(((*t, i), off, langs));
            off += 16 + 8;
        }
    }

    let mut data_entries: Vec<DataEntry> = Vec::new();
    for (idx, r) in res.iter().enumerate() {
        let _ = idx;
        data_entries.push(DataEntry {
            entry_off: off + 16 * data_entries.len(),
            size: r.3.len() as u32,
            reloc_off: 0,
            rva_off: 0,
            data: r.3.clone(),
        });
    }
    let data_off = off + 16 * data_entries.len();
    let _ = data_off;

    // 第二阶段：写字节
    let mut buf: Vec<u8> = Vec::new();
    let dir_header = |b: &mut Vec<u8>, n: u16| {
        b.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
        b.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
        b.extend_from_slice(&0u16.to_le_bytes()); // MajorVersion
        b.extend_from_slice(&0u16.to_le_bytes()); // MinorVersion
        b.extend_from_slice(&0u16.to_le_bytes()); // NumberOfNamedEntries
        b.extend_from_slice(&n.to_le_bytes()); // NumberOfIdEntries
    };

    // root
    dir_header(&mut buf, types.len() as u16);
    for (t, td_off, _) in &type_dirs {
        buf.extend_from_slice(&t.to_le_bytes());
        buf.extend_from_slice(&(0x8000_0000u32 | *td_off as u32).to_le_bytes());
    }
    // type dirs
    for (t, td_off, ids) in &type_dirs {
        debug_assert_eq!(buf.len(), *td_off);
        dir_header(&mut buf, ids.len() as u16);
        for i in ids {
            let ld = lang_dirs.iter().find(|x| x.0 .0 == *t && x.0 .1 == *i).unwrap();
            buf.extend_from_slice(&i.to_le_bytes());
            buf.extend_from_slice(&(0x8000_0000u32 | ld.1 as u32).to_le_bytes());
        }
    }
    // lang dirs
    for (key, ld_off, langs) in &lang_dirs {
        debug_assert_eq!(buf.len(), *ld_off);
        dir_header(&mut buf, langs.len() as u16);
        for (lang, idx) in langs {
            let _ = key;
            buf.extend_from_slice(&lang.to_le_bytes());
            let e_off = data_entries[*idx].entry_off as u32;
            buf.extend_from_slice(&e_off.to_le_bytes());
        }
    }
    // data entries（OffsetToData 先放节内偏移作为重定位加数）
    for de in data_entries.iter_mut() {
        debug_assert_eq!(buf.len(), de.entry_off);
        de.reloc_off = buf.len();
        buf.extend_from_slice(&0u32.to_le_bytes()); // OffsetToData（待链接器修正）
        buf.extend_from_slice(&de.size.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes()); // CodePage
        buf.extend_from_slice(&0u32.to_le_bytes()); // Reserved
    }
    // data blobs（8 字节对齐）
    for de in data_entries.iter_mut() {
        while buf.len() % 8 != 0 {
            buf.push(0);
        }
        de.rva_off = buf.len();
        buf.extend_from_slice(&de.data);
    }
    while buf.len() % 8 != 0 {
        buf.push(0);
    }

    let mut relocs: Vec<(u32, u32)> = Vec::new();
    for de in &data_entries {
        let pos = de.reloc_off;
        buf[pos..pos + 4].copy_from_slice(&(de.rva_off as u32).to_le_bytes());
        relocs.push((pos as u32, de.rva_off as u32));
    }
    (buf, relocs)
}

// ------------------------------------------------------------- COFF 目标文件

fn build_coff(rsrc: &[u8], relocs: &[(u32, u32)], machine: u16, reloc_type: u16) -> Vec<u8> {
    let section_data_off: usize = 20 + 40;
    let nrel = relocs.len();
    let mut reloc_tab_off = section_data_off + rsrc.len();
    while reloc_tab_off % 4 != 0 {
        reloc_tab_off += 1;
    }
    let mut sym_off = reloc_tab_off + 10 * nrel;
    while sym_off % 4 != 0 {
        sym_off += 1;
    }

    let mut out: Vec<u8> = Vec::new();
    // COFF 文件头
    out.extend_from_slice(&machine.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // NumberOfSections
    out.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
    out.extend_from_slice(&(sym_off as u32).to_le_bytes()); // PointerToSymbolTable
    out.extend_from_slice(&1u32.to_le_bytes()); // NumberOfSymbols（.rsrc 节符号）
    out.extend_from_slice(&0u16.to_le_bytes()); // SizeOfOptionalHeader
    out.extend_from_slice(&0u16.to_le_bytes()); // Characteristics

    // 节表：.rsrc
    out.extend_from_slice(b".rsrc\0\0\0");
    out.extend_from_slice(&(rsrc.len() as u32).to_le_bytes()); // VirtualSize
    out.extend_from_slice(&0u32.to_le_bytes()); // VirtualAddress
    out.extend_from_slice(&(rsrc.len() as u32).to_le_bytes()); // SizeOfRawData
    out.extend_from_slice(&(section_data_off as u32).to_le_bytes()); // PointerToRawData
    out.extend_from_slice(&(reloc_tab_off as u32).to_le_bytes()); // PointerToRelocations
    out.extend_from_slice(&0u32.to_le_bytes()); // PointerToLinenumbers
    out.extend_from_slice(&(nrel as u16).to_le_bytes()); // NumberOfRelocations
    out.extend_from_slice(&0u16.to_le_bytes()); // NumberOfLinenumbers
    out.extend_from_slice(&0x4000_0040u32.to_le_bytes()); // INITIALIZED_DATA | MEM_READ
    debug_assert_eq!(out.len(), section_data_off);

    out.extend_from_slice(rsrc);
    while out.len() < reloc_tab_off {
        out.push(0);
    }
    for (field_off, _target) in relocs {
        out.extend_from_slice(&field_off.to_le_bytes()); // VirtualAddress
        out.extend_from_slice(&0u32.to_le_bytes()); // SymbolTableIndex → .rsrc 节符号
        out.extend_from_slice(&reloc_type.to_le_bytes());
    }
    while out.len() < sym_off {
        out.push(0);
    }
    // 符号表项（18 字节）：.rsrc 节符号 STATIC
    out.extend_from_slice(&[0u8; 8]); // Name
    out.extend_from_slice(&0u32.to_le_bytes()); // Value
    out.extend_from_slice(&1i16.to_le_bytes()); // SectionNumber
    out.extend_from_slice(&0u16.to_le_bytes()); // Type
    out.push(3); // StorageClass = IMAGE_SYM_CLASS_STATIC
    out.push(0); // NumberOfAuxSymbols
    out.extend_from_slice(&0u32.to_le_bytes()); // 空字符串表
    out
}
