/// Manual PE64 parser — just enough to find sections, pdata, and resolve functions.

#[derive(Debug, Clone)]
pub struct SectionInfo {
    pub name: String,
    pub virtual_address: u32,
    pub virtual_size: u32,
    pub raw_offset: u32,
    pub raw_size: u32,
    pub characteristics: u32,
}

impl SectionInfo {
    pub fn is_executable(&self) -> bool {
        self.characteristics & 0x2000_0000 != 0
    }

    pub fn is_readable(&self) -> bool {
        self.characteristics & 0x4000_0000 != 0
    }
}

#[derive(Debug, Clone)]
pub struct RuntimeFunction {
    pub begin_address: u32,
    pub end_address: u32,
    pub unwind_info_address: u32,
}

#[derive(Debug)]
pub struct PeInfo {
    pub image_base: u64,
    pub sections: Vec<SectionInfo>,
    pub exception_dir_rva: u32,
    pub exception_dir_size: u32,
}

fn read_u16(data: &[u8], off: usize) -> u16 {
    u16::from_le_bytes(data[off..off + 2].try_into().unwrap())
}

fn read_u32(data: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(data[off..off + 4].try_into().unwrap())
}

fn read_u64(data: &[u8], off: usize) -> u64 {
    u64::from_le_bytes(data[off..off + 8].try_into().unwrap())
}

impl PeInfo {
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        if data.len() < 64 || &data[0..2] != b"MZ" {
            return Err("Not a valid PE file (bad DOS header)".into());
        }

        let e_lfanew = read_u32(data, 0x3C) as usize;
        if e_lfanew + 4 > data.len() || &data[e_lfanew..e_lfanew + 4] != b"PE\0\0" {
            return Err("Invalid PE signature".into());
        }

        let coff = e_lfanew + 4;
        let machine = read_u16(data, coff);
        if machine != 0x8664 {
            return Err(format!("Not an x86-64 PE (machine=0x{machine:04X})"));
        }
        let num_sections = read_u16(data, coff + 2) as usize;
        let opt_hdr_size = read_u16(data, coff + 16) as usize;

        let opt = coff + 20;
        let magic = read_u16(data, opt);
        if magic != 0x20B {
            return Err("Not a PE32+ (64-bit) image".into());
        }

        let image_base = read_u64(data, opt + 24);

        // Data directory index 3 = exception table (.pdata)
        let dd3 = opt + 112 + 3 * 8;
        let exception_dir_rva = read_u32(data, dd3);
        let exception_dir_size = read_u32(data, dd3 + 4);

        let sec_start = opt + opt_hdr_size;
        let mut sections = Vec::with_capacity(num_sections);
        for i in 0..num_sections {
            let s = sec_start + i * 40;
            if s + 40 > data.len() {
                break;
            }
            let name = std::str::from_utf8(&data[s..s + 8])
                .unwrap_or("")
                .trim_end_matches('\0')
                .to_string();
            sections.push(SectionInfo {
                name,
                virtual_size: read_u32(data, s + 8),
                virtual_address: read_u32(data, s + 12),
                raw_size: read_u32(data, s + 16),
                raw_offset: read_u32(data, s + 20),
                characteristics: read_u32(data, s + 36),
            });
        }

        Ok(PeInfo {
            image_base,
            sections,
            exception_dir_rva,
            exception_dir_size,
        })
    }

    pub fn rva_to_offset(&self, rva: u32) -> Option<usize> {
        for s in &self.sections {
            if rva >= s.virtual_address && rva < s.virtual_address + s.raw_size {
                return Some((rva - s.virtual_address + s.raw_offset) as usize);
            }
        }
        None
    }

    pub fn offset_to_rva(&self, offset: usize) -> Option<u32> {
        let off = offset as u32;
        for s in &self.sections {
            if off >= s.raw_offset && off < s.raw_offset + s.raw_size {
                return Some(off - s.raw_offset + s.virtual_address);
            }
        }
        None
    }

    pub fn find_section(&self, name: &str) -> Option<&SectionInfo> {
        self.sections.iter().find(|s| s.name == name)
    }

    pub fn section_data<'a>(&self, sec: &SectionInfo, file: &'a [u8]) -> &'a [u8] {
        let start = sec.raw_offset as usize;
        let end = (start + sec.raw_size as usize).min(file.len());
        &file[start..end]
    }

    // ----- .pdata -----

    pub fn parse_runtime_functions(&self, file: &[u8]) -> Vec<RuntimeFunction> {
        let mut funcs = Vec::new();
        let Some(base) = self.rva_to_offset(self.exception_dir_rva) else {
            return funcs;
        };
        let count = self.exception_dir_size as usize / 12;
        for i in 0..count {
            let o = base + i * 12;
            if o + 12 > file.len() {
                break;
            }
            let begin = read_u32(file, o);
            let end = read_u32(file, o + 4);
            let unwind = read_u32(file, o + 8);
            if begin == 0 && end == 0 {
                break;
            }
            funcs.push(RuntimeFunction {
                begin_address: begin,
                end_address: end,
                unwind_info_address: unwind,
            });
        }
        funcs
    }

    pub fn find_function_start(
        &self,
        code_rva: u32,
        file: &[u8],
        funcs: &[RuntimeFunction],
    ) -> Option<u32> {
        let idx = funcs.partition_point(|f| f.begin_address <= code_rva);
        if idx == 0 {
            return None;
        }
        let f = &funcs[idx - 1];
        if code_rva < f.end_address {
            Some(self.resolve_chain(f, file))
        } else {
            None
        }
    }

    fn resolve_chain(&self, func: &RuntimeFunction, file: &[u8]) -> u32 {
        let mut cur = func.clone();
        for _ in 0..16 {
            let Some(off) = self.rva_to_offset(cur.unwind_info_address) else {
                return cur.begin_address;
            };
            if off + 4 > file.len() {
                return cur.begin_address;
            }
            let flags = (file[off] >> 3) & 0x1F;
            if flags & 0x04 == 0 {
                return cur.begin_address;
            }
            let count_of_codes = file[off + 2] as usize;
            let after_codes = off + 4 + count_of_codes * 2;
            let chain = (after_codes + 3) & !3;
            if chain + 12 > file.len() {
                return cur.begin_address;
            }
            cur = RuntimeFunction {
                begin_address: read_u32(file, chain),
                end_address: read_u32(file, chain + 4),
                unwind_info_address: read_u32(file, chain + 8),
            };
        }
        cur.begin_address
    }
}
