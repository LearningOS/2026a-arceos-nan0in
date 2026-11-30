//! The two read-only virtual resources provided by this exercise.
use crate::regs::{GeneralPurposeRegisters, GprIndex};

pub const VIRTUAL_HART_ID: usize = 0x1234;
pub const MMIO_ADDRESS: usize = 0x40;
pub const MMIO_VALUE: usize = 0x6688;

/// Recognizes CSRRS rd, mhartid, x0 (the `csrr` read-only pseudo-instruction).
pub fn csr_read(instruction: u32) -> Option<(GprIndex, usize)> {
    if instruction & 0x7f != 0x73
        || (instruction >> 12) & 7 != 2
        || (instruction >> 15) & 31 != 0
        || instruction >> 20 != 0xf14
    {
        return None;
    }
    Some((
        GprIndex::from_raw((instruction >> 7) & 31)?,
        VIRTUAL_HART_ID,
    ))
}

/// Emulates an RV64 LD from the fixture's read-only eight-byte MMIO register.
pub fn mmio_read(
    instruction: u32,
    regs: &GeneralPurposeRegisters,
    fault: usize,
) -> Option<(GprIndex, usize)> {
    if instruction & 0x7f != 3 || (instruction >> 12) & 7 != 3 {
        return None;
    }
    let base = GprIndex::from_raw((instruction >> 15) & 31)?;
    let immediate = ((instruction as i32) >> 20) as isize;
    let address = regs.reg(base).wrapping_add(immediate as usize);
    if address != MMIO_ADDRESS || fault != address {
        return None;
    }
    Some((GprIndex::from_raw((instruction >> 7) & 31)?, MMIO_VALUE))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_read_only_mhartid_access_is_emulated() {
        assert_eq!(csr_read(0xf14025f3), Some((GprIndex::A1, 0x1234)));
        assert_eq!(csr_read(0xf14015f3), None); // CSRRW is not a read-only access.
        assert_eq!(csr_read(0xc00025f3), None); // An unrelated CSR.
    }
    #[test]
    fn mmio_load_checks_instruction_address_and_destination() {
        let mut regs = GeneralPurposeRegisters::default();
        assert_eq!(
            mmio_read(0x04003503, &regs, 0x40),
            Some((GprIndex::A0, 0x6688))
        );
        assert_eq!(mmio_read(0x04003503, &regs, 0x48), None);
        assert_eq!(mmio_read(0x04003023, &regs, 0x40), None); // Store, not LD.
        regs.set_reg(GprIndex::RA, 0x20);
        assert_eq!(
            mmio_read(0x0200b503, &regs, 0x40),
            Some((GprIndex::A0, 0x6688))
        );
        regs.set_reg(GprIndex::Zero, 99);
        assert_eq!(regs.reg(GprIndex::Zero), 0);
    }
}
