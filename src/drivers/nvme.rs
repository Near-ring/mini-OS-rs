use core::{
    ptr::{copy_nonoverlapping, read_volatile, write_volatile},
    sync::atomic::{Ordering, compiler_fence},
};

use crate::{
    arch::x86_64::{mmio::Mmio, paging},
    drivers::pci,
    memory::dma::{DmaPage, clear_page, physical_address},
};

mod command;

use command::{Completion, Submission};

const REG_CAP: usize = 0x00;
const REG_CC: usize = 0x14;
const REG_CSTS: usize = 0x1c;
const REG_AQA: usize = 0x24;
const REG_ASQ: usize = 0x28;
const REG_ACQ: usize = 0x30;
const DOORBELL_BASE: usize = 0x1000;

const QUEUE_DEPTH: u16 = 2;
const POLL_LIMIT: usize = 20_000_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    ControllerNotFound,
    UnsupportedBar,
    InsufficientQueueEntries,
    UnsupportedPageSize,

    ControllerFault,
    Timeout,
    CommandFailed,
    UnsupportedNamespace,
    LbaOutOfRange,
}

struct Queue {
    submission: *mut Submission,
    completion: *mut Completion,
    id: u16,
    submission_tail: u16,
    completion_head: u16,
    completion_phase: u16,
}

pub struct Controller {
    registers: Mmio,
    doorbell_stride: usize,
    admin: Queue,
    io: Queue,
    namespace_size: u64,
}

static mut ADMIN_SUBMISSION: DmaPage = DmaPage::new();
static mut ADMIN_COMPLETION: DmaPage = DmaPage::new();
static mut IO_SUBMISSION: DmaPage = DmaPage::new();
static mut IO_COMPLETION: DmaPage = DmaPage::new();
static mut IDENTIFY_BUFFER: DmaPage = DmaPage::new();
static mut READ_BUFFER: DmaPage = DmaPage::new();

impl Controller {
    /// Discovers and initializes the first PCI NVM Express controller.
    ///
    /// This polling driver uses namespace 1 and supports one 512-byte logical-block read at
    /// a time. DMA addresses are identity-mapped physical addresses below 4 GiB, so systems
    /// with an enabled IOMMU need an identity DMA domain before using this driver.
    pub fn initialize() -> Result<Self, Error> {
        let address = pci::Address::find(0x01, 0x08, 0x02).ok_or(Error::ControllerNotFound)?;
        let bar = address.bar0().ok_or(Error::UnsupportedBar)?;
        if bar & 0xfff != 0 {
            return Err(Error::UnsupportedBar);
        }

        address.enable_memory_and_bus_mastering();
        unsafe { paging::map_mmio_uncached(bar, 0x80_000) }.map_err(|_| Error::UnsupportedBar)?;

        let registers = unsafe { Mmio::new(bar as usize) };
        let cap = unsafe { registers.read_u64(REG_CAP) };
        let max_queue_entries = (cap & 0xffff) as u16 + 1;
        let mps_min = ((cap >> 48) & 0xf) as u8;

        if max_queue_entries < QUEUE_DEPTH {
            return Err(Error::InsufficientQueueEntries);
        }
        if mps_min != 0 {
            return Err(Error::UnsupportedPageSize);
        }

        let doorbell_stride = 4usize << ((cap >> 32) & 0xf);
        let mut controller = Self {
            registers,
            doorbell_stride,
            admin: Queue::new(
                core::ptr::addr_of_mut!(ADMIN_SUBMISSION) as *mut Submission,
                core::ptr::addr_of_mut!(ADMIN_COMPLETION) as *mut Completion,
                0,
            ),
            io: Queue::new(
                core::ptr::addr_of_mut!(IO_SUBMISSION) as *mut Submission,
                core::ptr::addr_of_mut!(IO_COMPLETION) as *mut Completion,
                1,
            ),
            namespace_size: 0,
        };

        unsafe { clear_dma_pages() };
        controller.enable()?;
        controller.create_io_queues()?;
        controller.identify_namespace()?;
        Ok(controller)
    }

    /// Reads exactly one 512-byte logical block from namespace 1.
    pub fn read_sector(&mut self, lba: u64, destination: &mut [u8; 512]) -> Result<(), Error> {
        if lba >= self.namespace_size {
            return Err(Error::LbaOutOfRange);
        }

        let mut command = Submission::new(0x02);
        command.dwords[1] = 1;
        command.set_prp1(physical_address(core::ptr::addr_of!(READ_BUFFER)));
        command.dwords[10] = lba as u32;
        command.dwords[11] = (lba >> 32) as u32;
        // CDW12 remains zero: NLB=0 means one logical block.
        self.submit_and_wait(false, command)?;

        unsafe {
            copy_nonoverlapping(
                core::ptr::addr_of!(READ_BUFFER) as *const u8,
                destination.as_mut_ptr(),
                destination.len(),
            );
        }
        Ok(())
    }

    fn enable(&mut self) -> Result<(), Error> {
        let cc = unsafe { self.registers.read_u32(REG_CC) };
        if cc & 1 != 0 {
            unsafe { self.registers.write_u32(REG_CC, cc & !1) }
            self.wait_ready(false)?;
        }

        unsafe {
            self.registers.write_u32(
                REG_AQA,
                u32::from(QUEUE_DEPTH - 1) | (u32::from(QUEUE_DEPTH - 1) << 16),
            );
            self.registers.write_u64(
                REG_ASQ,
                physical_address(core::ptr::addr_of!(ADMIN_SUBMISSION)),
            );
            self.registers.write_u64(
                REG_ACQ,
                physical_address(core::ptr::addr_of!(ADMIN_COMPLETION)),
            );
            // CC.EN | CSS=NVM | MPS=4 KiB | IOSQES=64 bytes | IOCQES=16 bytes.
            self.registers.write_u32(REG_CC, 1 | (6 << 16) | (4 << 20));
        }
        self.wait_ready(true)
    }

    fn create_io_queues(&mut self) -> Result<(), Error> {
        let mut queues = Submission::new(0x09);
        queues.dwords[10] = 0x07; // Set Features: Number of Queues.
        // A successful completion guarantees the controller allocated at least
        // one I/O queue pair. It may grant more pairs than this driver uses.
        self.submit_and_wait(true, queues)?;

        let mut completion_queue = Submission::new(0x05);
        completion_queue.set_prp1(physical_address(core::ptr::addr_of!(IO_COMPLETION)));
        completion_queue.dwords[10] = 1 | (u32::from(QUEUE_DEPTH - 1) << 16);
        completion_queue.dwords[11] = 1; // Physically contiguous, interrupts disabled.
        self.submit_and_wait(true, completion_queue)?;

        let mut submission_queue = Submission::new(0x01);
        submission_queue.set_prp1(physical_address(core::ptr::addr_of!(IO_SUBMISSION)));
        submission_queue.dwords[10] = 1 | (u32::from(QUEUE_DEPTH - 1) << 16);
        submission_queue.dwords[11] = 1 | (1 << 16); // Physically contiguous, CQID 1.
        self.submit_and_wait(true, submission_queue)?;
        Ok(())
    }

    fn identify_namespace(&mut self) -> Result<(), Error> {
        let mut command = Submission::new(0x06);
        command.dwords[1] = 1;
        command.set_prp1(physical_address(core::ptr::addr_of!(IDENTIFY_BUFFER)));
        self.submit_and_wait(true, command)?;

        let data = core::ptr::addr_of!(IDENTIFY_BUFFER) as *const u8;
        let namespace_size = unsafe { read_volatile(data as *const u64) };
        let flbas = unsafe { read_volatile(data.add(26)) };
        let lba_format = usize::from(flbas & 0x0f);
        let lba_format_data =
            unsafe { read_volatile(data.add(128 + lba_format * 4) as *const u32) };
        let lba_data_size = ((lba_format_data >> 16) & 0xff) as u8;
        if namespace_size == 0 || lba_data_size != 9 {
            return Err(Error::UnsupportedNamespace);
        }
        self.namespace_size = namespace_size;
        Ok(())
    }

    fn submit_and_wait(&mut self, admin: bool, command: Submission) -> Result<Completion, Error> {
        let registers = self.registers;
        let doorbell_stride = self.doorbell_stride;
        let queue = if admin { &mut self.admin } else { &mut self.io };
        unsafe {
            write_volatile(
                queue.submission.add(usize::from(queue.submission_tail)),
                command,
            )
        };
        queue.submission_tail = (queue.submission_tail + 1) % QUEUE_DEPTH;
        compiler_fence(Ordering::Release);
        unsafe {
            registers.write_u32(
                DOORBELL_BASE + usize::from(queue.id) * 2 * doorbell_stride,
                u32::from(queue.submission_tail),
            );
        }

        for _ in 0..POLL_LIMIT {
            let completion =
                unsafe { read_volatile(queue.completion.add(usize::from(queue.completion_head))) };
            if completion.status & 1 != queue.completion_phase {
                core::hint::spin_loop();
                continue;
            }
            compiler_fence(Ordering::Acquire);
            queue.completion_head = (queue.completion_head + 1) % QUEUE_DEPTH;
            if queue.completion_head == 0 {
                queue.completion_phase ^= 1;
            }
            unsafe {
                registers.write_u32(
                    DOORBELL_BASE + (usize::from(queue.id) * 2 + 1) * doorbell_stride,
                    u32::from(queue.completion_head),
                );
            }
            if completion.status & !1 != 0 || completion.command_id != 0 {
                return Err(Error::CommandFailed);
            }
            return Ok(completion);
        }
        Err(Error::Timeout)
    }

    fn wait_ready(&self, expected: bool) -> Result<(), Error> {
        for _ in 0..POLL_LIMIT {
            let status = unsafe { self.registers.read_u32(REG_CSTS) };
            if status & 0x2 != 0 {
                return Err(Error::ControllerFault);
            }
            if (status & 1 != 0) == expected {
                return Ok(());
            }
            core::hint::spin_loop();
        }
        Err(Error::Timeout)
    }
}

impl Queue {
    fn new(submission: *mut Submission, completion: *mut Completion, id: u16) -> Self {
        Self {
            submission,
            completion,
            id,
            submission_tail: 0,
            completion_head: 0,
            completion_phase: 1,
        }
    }
}

unsafe fn clear_dma_pages() {
    unsafe {
        for page in [
            core::ptr::addr_of_mut!(ADMIN_SUBMISSION),
            core::ptr::addr_of_mut!(ADMIN_COMPLETION),
            core::ptr::addr_of_mut!(IO_SUBMISSION),
            core::ptr::addr_of_mut!(IO_COMPLETION),
            core::ptr::addr_of_mut!(IDENTIFY_BUFFER),
            core::ptr::addr_of_mut!(READ_BUFFER),
        ] {
            clear_page(page);
        }
    }
}
