//! Refresh the ad hoc signature of our own thin Mach-O runtime after linking.
//! Load commands use the target byte order. The signature uses big endian.
//! Format: https://github.com/apple-oss-distributions/xnu/blob/main/osfmk/kern/cs_blobs.h
use anyhow::{Context, Result, bail, ensure};
use object::{LittleEndian, macho, read::macho::MachHeader};
use sha2::{Digest, Sha256};

fn signature(bytes: &[u8]) -> Result<(usize, usize)> {
    let header = macho::MachHeader64::<LittleEndian>::parse(bytes, 0)?;
    let mut commands = header.load_commands(LittleEndian, bytes, 0)?;
    while let Some(command) = commands.next()? {
        if command.cmd() == macho::LC_CODE_SIGNATURE {
            let info = command.data::<macho::LinkeditDataCommand<LittleEndian>>()?;
            return Ok((
                info.dataoff.get(LittleEndian) as usize,
                info.datasize.get(LittleEndian) as usize,
            ));
        }
    }
    bail!("missing Mach-O template signature")
}

fn field(blob: &[u8], at: usize) -> Result<usize> {
    let bytes = blob.get(at..at + 4).context("truncated Mach-O signature")?;
    Ok(u32::from_be_bytes(bytes.try_into()?) as usize)
}

pub(super) fn sign(bytes: &mut [u8]) -> Result<()> {
    let (offset, size) = signature(bytes)?;
    ensure!(offset + size <= bytes.len(), "truncated signature region");
    let (image, tail) = bytes.split_at_mut(offset);
    let blob = &mut tail[..size];
    // Apple's linker writes a SuperBlob with an indexed CodeDirectory.
    ensure!(field(blob, 0)? == 0xfade0cc0, "expected embedded signature");
    let len = field(blob, 4)?;
    let count = field(blob, 8)?;
    ensure!(
        len <= size && 12 + 8 * count <= len,
        "invalid signature index"
    );
    let mut start = None;
    for index in 0..count {
        let entry = 12 + 8 * index;
        let slot = field(blob, entry)?;
        if slot == 0 {
            start = Some(field(blob, entry + 4)?);
        }
    }
    let start = start.context("missing CodeDirectory")?;
    let dir = blob
        .get_mut(start..len)
        .context("invalid CodeDirectory offset")?;
    ensure!(field(dir, 0)? == 0xfade0c02, "invalid CodeDirectory");
    let length = field(dir, 4)?;
    ensure!(
        length >= 44 && length <= dir.len(),
        "invalid CodeDirectory size"
    );
    ensure!(field(dir, 12)? & 2 != 0, "expected an ad hoc signature");
    let hashes = field(dir, 16)?;
    let pages = field(dir, 28)?;
    ensure!(
        field(dir, 32)? == image.len(),
        "unexpected signed image length"
    );
    ensure!(dir[36] == 32 && dir[37] == 2, "expected SHA-256 code slots");
    let page_size = match dir[39] {
        0 => image.len().max(1),
        shift @ 1..=31 => 1usize << shift,
        _ => bail!("invalid Mach-O signing page size"),
    };
    ensure!(
        hashes >= 44 && pages == image.len().div_ceil(page_size) && hashes + pages * 32 <= length,
        "invalid Mach-O code slots"
    );
    for (page, hash) in image
        .chunks(page_size)
        .zip(dir[hashes..length].chunks_exact_mut(32))
    {
        hash.copy_from_slice(&Sha256::digest(page));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn template() -> Vec<u8> {
        let mut data = vec![0; 4099 + 128];
        for (at, value) in [
            (0, macho::MH_MAGIC_64),
            (16, 1),
            (20, 16),
            (32, macho::LC_CODE_SIGNATURE),
            (36, 16),
            (40, 4099),
            (44, 128),
        ] {
            data[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        let blob = &mut data[4099..];
        for (at, value) in [
            (0, 0xfade0cc0u32),
            (4, 128),
            (8, 1),
            (16, 20),
            (20, 0xfade0c02),
            (24, 108),
            (32, 2),
            (36, 44),
            (48, 2),
            (52, 4099),
        ] {
            blob[at..at + 4].copy_from_slice(&value.to_be_bytes());
        }
        blob[56..60].copy_from_slice(&[32, 2, 0, 12]);
        data
    }

    #[test]
    fn refreshes_full_and_partial_pages_without_changing_metadata() {
        let mut data = template();
        let original = data.clone();
        sign(&mut data).unwrap();
        assert_eq!(data[..4163], original[..4163]);
        assert_eq!(data[4163..4195], Sha256::digest(&data[..4096])[..]);
        assert_eq!(data[4195..], Sha256::digest(&data[4096..4099])[..]);
    }

    #[test]
    fn rejects_truncated_and_out_of_bounds_signatures() {
        let mut data = template();
        assert!(sign(&mut data[..4200]).is_err());
        data[4099 + 36] = 0xff;
        assert!(sign(&mut data).is_err());
    }
}
