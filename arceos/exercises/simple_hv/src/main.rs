#![cfg_attr(feature = "axstd", no_std)]
#![cfg_attr(feature = "axstd", no_main)]
#![feature(asm_const)]
#![feature(riscv_ext_intrinsics)]

extern crate alloc;
#[cfg(feature = "axstd")]
extern crate axstd as std;
#[macro_use]
extern crate axlog;

mod csrs;
mod emulate;
mod loader;
mod regs;
mod sbi;
mod task;
mod vcpu;

use crate::regs::GprIndex::{A0, A1};
use alloc::boxed::Box;
use axhal::mem::PhysAddr;
use csrs::defs::hstatus;
use csrs::{RiscvCsrTrait, CSR};
use loader::load_vm_image;
use riscv::register::{scause, sstatus, stval};
use sbi::SbiMessage;
use tock_registers::LocalRegisterCopy;
use vcpu::_run_guest;
use vcpu::VmCpuRegisters;

const VM_ENTRY: usize = 0x8020_0000;

// Sv39x4 needs a 16-KiB root, not the ordinary Sv39 4-KiB root.
#[repr(C, align(16384))]
struct GuestRootTable([u64; 2048]);

#[cfg_attr(feature = "axstd", no_mangle)]
fn main() {
    ax_println!("Hypervisor ...");

    // A new address space for vm.
    let mut uspace = axmm::new_user_aspace().unwrap();

    // Load vm binary file into address space.
    if let Err(e) = load_vm_image("/sbin/skernel2", &mut uspace) {
        panic!("Cannot load app! {:?}", e);
    }

    // Setup context to prepare to enter guest mode.
    let mut ctx = VmCpuRegisters::default();
    prepare_guest_context(&mut ctx);

    // Setup pagetable for 2nd address mapping.
    let mut guest_root = Box::new(GuestRootTable([0; 2048]));
    unsafe {
        // Copy only the lower user half. The inherited host-kernel mappings
        // in AddrSpace's upper half must not become guest-physical aliases.
        core::ptr::copy_nonoverlapping(
            axhal::mem::phys_to_virt(uspace.page_table_root()).as_ptr() as *const u64,
            guest_root.0.as_mut_ptr(),
            256,
        );
    }
    let ept_root = axhal::mem::virt_to_phys((guest_root.0.as_ptr() as usize).into());
    assert_eq!(usize::from(ept_root) % 16384, 0);
    let host_hgatp: usize;
    unsafe {
        core::arch::asm!("csrr {}, hgatp", out(reg) host_hgatp);
    }
    prepare_vm_pgtable(ept_root);

    // Kick off vm and wait for it to exit.
    while !run_guest(&mut ctx, &uspace) {}

    // Stop using the guest root before its Box and child page tables drop.
    unsafe {
        core::arch::asm!("csrw hgatp, {}", in(reg) host_hgatp);
        core::arch::riscv64::hfence_gvma_all();
    }
    ax_println!("Hypervisor ok!");
}

fn prepare_vm_pgtable(ept_root: PhysAddr) {
    let hgatp = 8usize << 60 | usize::from(ept_root) >> 12;
    unsafe {
        core::arch::asm!(
            "csrw hgatp, {hgatp}",
            hgatp = in(reg) hgatp,
        );
        core::arch::riscv64::hfence_gvma_all();
    }
}

fn run_guest(ctx: &mut VmCpuRegisters, aspace: &axmm::AddrSpace) -> bool {
    // The assembly temporarily replaces stvec/sscratch and sstatus. A host
    // interrupt must not observe a half-swapped context.
    let irqs_enabled = axhal::arch::irqs_enabled();
    axhal::arch::disable_irqs();
    let host_hstatus = CSR.hstatus.get_value();
    unsafe {
        _run_guest(ctx);
    }
    CSR.hstatus.write_value(host_hstatus);
    let shutdown = vmexit_handler(ctx, aspace);
    if irqs_enabled {
        axhal::arch::enable_irqs();
    }
    shutdown
}

#[allow(unreachable_code)]
fn vmexit_handler(ctx: &mut VmCpuRegisters, aspace: &axmm::AddrSpace) -> bool {
    use scause::{Exception, Trap};

    let scause = scause::read();
    match scause.cause() {
        Trap::Exception(Exception::VirtualSupervisorEnvCall) => {
            let sbi_msg = SbiMessage::from_regs(ctx.guest_regs.gprs.a_regs()).ok();
            ax_println!("VmExit Reason: VSuperEcall: {:?}", sbi_msg);
            if let Some(msg) = sbi_msg {
                match msg {
                    SbiMessage::Reset(_) => {
                        let a0 = ctx.guest_regs.gprs.reg(A0);
                        let a1 = ctx.guest_regs.gprs.reg(A1);
                        ax_println!("a0 = {:#x}, a1 = {:#x}", a0, a1);
                        assert_eq!(a0, 0x6688);
                        assert_eq!(a1, 0x1234);
                        ax_println!("Shutdown vm normally!");
                        return true;
                    }
                    _ => {
                        ctx.guest_regs
                            .gprs
                            .set_reg(A0, sbi::SBI_ERR_NOT_SUPPORTED as usize);
                        ctx.guest_regs.gprs.set_reg(A1, 0);
                        ctx.guest_regs.sepc += 4;
                    }
                }
            } else {
                panic!("bad sbi message! ");
            }
        }
        Trap::Exception(Exception::IllegalInstruction) => {
            let instruction = read_guest_instruction(aspace, ctx.guest_regs.sepc);
            let (rd, value) =
                emulate::csr_read(instruction).expect("unsupported guest instruction/CSR access");
            ctx.guest_regs.gprs.set_reg(rd, value);
            ctx.guest_regs.sepc += 4;
        }
        Trap::Exception(Exception::LoadGuestPageFault) => {
            let instruction = read_guest_instruction(aspace, ctx.guest_regs.sepc);
            let (rd, value) = emulate::mmio_read(instruction, &ctx.guest_regs.gprs, stval::read())
                .expect("unsupported guest load/device address");
            ctx.guest_regs.gprs.set_reg(rd, value);
            ctx.guest_regs.sepc += 4;
        }
        _ => {
            panic!(
                "Unhandled trap: {:?}, sepc: {:#x}, stval: {:#x}",
                scause.cause(),
                ctx.guest_regs.sepc,
                stval::read()
            );
        }
    }
    false
}

fn prepare_guest_context(ctx: &mut VmCpuRegisters) {
    // This minimal hypervisor handles guest exceptions itself.
    CSR.hedeleg.write_value(0);
    CSR.hideleg.write_value(0);
    unsafe {
        core::arch::asm!("csrw vsatp, zero", "csrw vsie, zero", "csrw vstvec, zero");
    }
    // Set hstatus
    let mut hstatus =
        LocalRegisterCopy::<usize, hstatus::Register>::new(riscv::register::hstatus::read().bits());
    // Set Guest bit in order to return to guest mode.
    hstatus.modify(hstatus::spv::Guest);
    // Set SPVP bit in order to accessing VS-mode memory from HS-mode.
    hstatus.modify(hstatus::spvp::Supervisor);
    ctx.guest_regs.hstatus = hstatus.get();

    // Set sstatus in guest mode.
    let mut sstatus = sstatus::read();
    sstatus.set_spp(sstatus::SPP::Supervisor);
    ctx.guest_regs.sstatus = sstatus.bits();
    // Return to entry to start vm.
    ctx.guest_regs.sepc = VM_ENTRY;
}

// This guest runs with vsatp=0: its instruction addresses are guest-physical.
// Translate through the stage-2 address space rather than dereferencing them
// as host pointers.
fn read_guest_instruction(aspace: &axmm::AddrSpace, pc: usize) -> u32 {
    let mut bytes = [0u8; 4];
    aspace
        .read(pc.into(), &mut bytes)
        .expect("unmapped guest instruction");
    u32::from_le_bytes(bytes)
}
