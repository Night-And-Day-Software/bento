//! Link a host object against the prelinked runtime embedded in the compiler.
//! Slot addresses are relative to the image, so ASLR stays enabled.
use anyhow::{Context, Result, ensure};
use object::{Object, ObjectSection, ObjectSymbol};
use std::{collections::HashMap, io::Write, path::Path};

static TEMPLATE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/parcel-runtime.exe"));

pub(super) fn link(object: &[u8], output: &Path) -> Result<()> {
    let file = object::File::parse(TEMPLATE)?;
    let base = if cfg!(target_os = "macos") {
        0x100000000
    } else {
        file.relative_address_base()
    };
    let mut exports = HashMap::new();
    let mut register = |name: &str, address: u64| -> Result<()> {
        let name = if cfg!(target_os = "macos") {
            name.strip_prefix('_').unwrap_or(name)
        } else {
            name
        };
        if name.starts_with("bt_") || name.starts_with("parcel_") || cfg!(windows) {
            exports.insert(
                name.strip_prefix("parcel_crt_").unwrap_or(name).to_owned(),
                u32::try_from(
                    address
                        .checked_sub(base)
                        .context("invalid runtime address")?,
                )?,
            );
        }
        Ok(())
    };
    if cfg!(windows) {
        for e in file.exports()? {
            register(std::str::from_utf8(e.name())?, e.address())?;
        }
    } else {
        // Assembly labels can be global ELF STT_NOTYPE symbols. Require a
        // backing section so imported names cannot shadow runtime exports.
        for s in file
            .symbols()
            .filter(|s| s.section_index().is_some() && s.is_global())
        {
            register(s.name()?, s.address())?;
        }
    }
    let slot = |name: &str| {
        exports
            .get(name)
            .copied()
            .with_context(|| format!("missing runtime slot {name}"))
    };
    let code_start = slot("parcel_code")?;
    let data_start = slot("parcel_data")?;
    let (code, data, main, fixups) =
        super::coff::relocate(object, &exports, code_start, 0, Some(data_start))?;
    ensure!(
        code.len() <= 16 * 1024 * 1024 && data.len() <= 4 * 1024 * 1024 && fixups.len() < 65536,
        "program exceeds standalone runtime capacity (16 MiB code, 4 MiB data, 65535 pointers)"
    );
    let mut image = TEMPLATE.to_vec();
    let mut put = |name: &str, bytes: &[u8]| -> Result<()> {
        let address = base + u64::from(slot(name)?);
        let (offset, _) = file
            .sections()
            .find_map(|s| {
                s.file_range().and_then(|(off, len)| {
                    let delta = address.checked_sub(s.address())?;
                    (delta + bytes.len() as u64 <= len).then_some((off + delta, len))
                })
            })
            .context("runtime slot is not file-backed")?;
        image[offset as usize..offset as usize + bytes.len()].copy_from_slice(bytes);
        Ok(())
    };
    put("parcel_code", &code)?;
    put("parcel_data", &data)?;
    put("parcel_entry", &main.to_le_bytes())?;
    if !cfg!(windows) {
        put("parcel_origin", &code_start.to_le_bytes())?;
    }
    let mut table = (fixups.len() as u32).to_le_bytes().to_vec();
    for rva in fixups {
        ensure!(
            rva >= data_start && u64::from(rva) + 8 <= u64::from(data_start) + data.len() as u64,
            "pointer outside writable data"
        );
        table.extend_from_slice(&rva.to_le_bytes());
    }
    put("parcel_fixups", &table)?;
    #[cfg(target_os = "macos")]
    super::sign::sign(&mut image)?;
    let dir = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(&image)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tmp.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o755))?;
    }
    tmp.persist(output)?;
    Ok(())
}
