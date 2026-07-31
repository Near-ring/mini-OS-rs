use crate::arch::x86_64::io;

const CONFIG_ADDRESS: u16 = 0xcf8;
const CONFIG_DATA: u16 = 0xcfc;
const COMMAND_OFFSET: u8 = 0x04;
const BAR0_OFFSET: u8 = 0x10;
const HEADER_TYPE_OFFSET: u8 = 0x0c;
const CLASS_OFFSET: u8 = 0x08;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Address {
    bus: u8,
    device: u8,
    function: u8,
}

impl Address {
    /// Finds the first PCI function matching a class, subclass, and interface.
    pub fn find(class: u8, subclass: u8, programming_interface: u8) -> Option<Self> {
        for bus in 0..=u8::MAX {
            for device in 0..32 {
                let address = Self {
                    bus,
                    device,
                    function: 0,
                };
                if !address.present() {
                    continue;
                }

                let functions = if address.header_type() & 0x80 != 0 {
                    8
                } else {
                    1
                };
                for function in 0..functions {
                    let address = Self {
                        bus,
                        device,
                        function,
                    };
                    if address.present()
                        && address.class_code() == (class, subclass, programming_interface)
                    {
                        return Some(address);
                    }
                }
            }
        }
        None
    }

    /// Returns the base address in BAR0 when it is a memory BAR.
    pub fn bar0(self) -> Option<u64> {
        let low = self.read_u32(BAR0_OFFSET);
        if low & 1 != 0 {
            return None;
        }

        let address_type = (low >> 1) & 0b11;
        let base = u64::from(low & !0xf);
        match address_type {
            0 => Some(base),
            0b10 => Some(base | (u64::from(self.read_u32(BAR0_OFFSET + 4)) << 32)),
            _ => None,
        }
    }

    /// Enables PCI memory-space decoding and bus-master DMA.
    pub fn enable_memory_and_bus_mastering(self) {
        let command = self.read_u32(COMMAND_OFFSET);
        self.write_u32(COMMAND_OFFSET, command | 0x0006);
    }

    fn present(self) -> bool {
        self.read_u32(0) & 0xffff != 0xffff
    }

    fn header_type(self) -> u8 {
        ((self.read_u32(HEADER_TYPE_OFFSET) >> 16) & 0xff) as u8
    }

    fn class_code(self) -> (u8, u8, u8) {
        let value = self.read_u32(CLASS_OFFSET);
        ((value >> 24) as u8, (value >> 16) as u8, (value >> 8) as u8)
    }

    fn read_u32(self, offset: u8) -> u32 {
        unsafe {
            io::write_u32(CONFIG_ADDRESS, self.config_address(offset));
            io::read_u32(CONFIG_DATA)
        }
    }

    fn write_u32(self, offset: u8, value: u32) {
        unsafe {
            io::write_u32(CONFIG_ADDRESS, self.config_address(offset));
            io::write_u32(CONFIG_DATA, value);
        }
    }

    fn config_address(self, offset: u8) -> u32 {
        0x8000_0000
            | (u32::from(self.bus) << 16)
            | (u32::from(self.device) << 11)
            | (u32::from(self.function) << 8)
            | u32::from(offset & 0xfc)
    }
}
