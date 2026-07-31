#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Submission {
    pub(super) dwords: [u32; 16],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Completion {
    pub(super) result: u32,
    pub(super) reserved: u32,
    pub(super) sq_head: u16,
    pub(super) sq_id: u16,
    pub(super) command_id: u16,
    pub(super) status: u16,
}

impl Submission {
    pub(super) const fn new(opcode: u8) -> Self {
        let mut dwords = [0; 16];
        dwords[0] = u32::from_le_bytes([opcode, 0, 0, 0]);
        Self { dwords }
    }

    pub(super) fn set_prp1(&mut self, address: u64) {
        self.dwords[6] = address as u32;
        self.dwords[7] = (address >> 32) as u32;
    }
}
