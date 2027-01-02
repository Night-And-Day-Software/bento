//! Resolve the instruction relocations emitted by Cranelift on AArch64.
use anyhow::{Result, bail, ensure};
use object::{RelocationFlags, elf::*, macho::*};

pub(super) fn needs_got(flags: RelocationFlags) -> bool {
    matches!(
        flags,
        RelocationFlags::Elf {
            r_type: R_AARCH64_ADR_GOT_PAGE | R_AARCH64_LD64_GOT_LO12_NC
        } | RelocationFlags::MachO {
            r_type: ARM64_RELOC_GOT_LOAD_PAGE21 | ARM64_RELOC_GOT_LOAD_PAGEOFF12,
            ..
        }
    )
}
pub(super) fn apply(
    place: &mut [u8],
    flags: RelocationFlags,
    pc: u32,
    target: u32,
    addend: i64,
) -> Result<()> {
    let ins = u32::from_le_bytes(place[..4].try_into()?);
    let dest = i64::from(target) + addend;
    let bits = match flags {
        RelocationFlags::Elf {
            r_type: R_AARCH64_CALL26 | R_AARCH64_JUMP26,
        }
        | RelocationFlags::MachO {
            r_type: ARM64_RELOC_BRANCH26,
            ..
        } => {
            let delta = dest - i64::from(pc);
            ensure!(
                delta % 4 == 0 && (-(1 << 27)..1 << 27).contains(&delta),
                "branch out of range"
            );
            (ins & 0xfc000000) | ((delta >> 2) as u32 & 0x03ffffff)
        }
        RelocationFlags::Elf {
            r_type: R_AARCH64_ADR_PREL_PG_HI21 | R_AARCH64_ADR_GOT_PAGE,
        }
        | RelocationFlags::MachO {
            r_type: ARM64_RELOC_PAGE21 | ARM64_RELOC_GOT_LOAD_PAGE21,
            ..
        } => {
            let pages = (dest >> 12) - (i64::from(pc) >> 12);
            ensure!((-(1 << 20)..1 << 20).contains(&pages), "ADRP out of range");
            let v = pages as u32;
            (ins & !0x60ffffe0) | ((v & 3) << 29) | (((v >> 2) & 0x7ffff) << 5)
        }
        RelocationFlags::Elf {
            r_type:
                R_AARCH64_ADD_ABS_LO12_NC | R_AARCH64_LD64_GOT_LO12_NC | R_AARCH64_LDST64_ABS_LO12_NC,
        }
        | RelocationFlags::MachO {
            r_type: ARM64_RELOC_PAGEOFF12 | ARM64_RELOC_GOT_LOAD_PAGEOFF12,
            ..
        } => {
            let scale = if ins & 0x3b000000 == 0x39000000 {
                ins >> 30
            } else {
                0
            };
            let offset = dest as u32 & 4095;
            ensure!(offset.is_multiple_of(1 << scale), "misaligned page offset");
            (ins & !(4095 << 10)) | ((offset >> scale) << 10)
        }
        _ => bail!("unsupported ARM64 relocation {flags:?}"),
    };
    place[..4].copy_from_slice(&bits.to_le_bytes());
    Ok(())
}
