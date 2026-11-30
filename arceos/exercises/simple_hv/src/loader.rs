use crate::VM_ENTRY;
use axhal::mem::PAGE_SIZE_4K;
use axhal::paging::MappingFlags;
use axmm::AddrSpace;
use std::io;

pub fn load_vm_image(fname: &str, uspace: &mut AddrSpace) -> io::Result<()> {
    ax_println!("app: {}", fname);
    let image = std::fs::read(fname)?;
    if image.is_empty() {
        return Err(io::Error::InvalidInput);
    }
    let size = image
        .len()
        .checked_add(PAGE_SIZE_4K - 1)
        .ok_or(io::Error::InvalidInput)?
        & !(PAGE_SIZE_4K - 1);
    uspace.map_alloc(
        VM_ENTRY.into(),
        size,
        MappingFlags::READ | MappingFlags::WRITE | MappingFlags::EXECUTE | MappingFlags::USER,
        true,
    )?;
    // AddrSpace::write translates page by page and copies only valid image bytes.
    // The old code copied 4096 bytes from a 64-byte stack buffer (out of bounds).
    uspace.write(VM_ENTRY.into(), &image)?;
    Ok(())
}
