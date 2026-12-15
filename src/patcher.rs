/// Core patching logic: find experiment gate strings, trace references through
/// string-slice structs and/or direct LEA/MOV instructions, then patch the
/// containing functions to always return true.

use crate::pe::PeInfo;
use crate::pe::RuntimeFunction;
use std::collections::HashSet;

// ---- public types ----

#[derive(Debug, Clone)]
pub struct ExperimentMatch {
    pub name: String,
    /// RVA of the raw string bytes
    pub string_rva: u32,
    /// Virtual address (ImageBase + RVA)
    pub string_va: u64,
    /// Byte length of the experiment name
    pub string_len: usize,
}

#[derive(Debug, Clone)]
pub struct PatchTarget {
    pub experiment_name: String,
    pub function_rva: u32,
    pub function_va: u64,
    pub already_patched: bool,
}

// ---- engine ----

pub struct PatchEngine {
    pe: PeInfo,
    runtime_functions: Vec<RuntimeFunction>,
    pub verbose: bool,
}

/// An address to search for in .text, tagged with the experiment index it belongs to.
struct SearchTarget {
    va: u64,
    exp_idx: usize,
    label: &'static str,
}

impl PatchEngine {
    pub fn new(data: &[u8]) -> Result<Self, String> {
        let pe = PeInfo::parse(data)?;
        let runtime_functions = pe.parse_runtime_functions(data);
        Ok(Self {
            pe,
            runtime_functions,
            verbose: false,
        })
    }

    pub fn pe(&self) -> &PeInfo {
        &self.pe
    }

    // ----------------------------------------------------------------
    //  Step 1  –  find experiment strings
    // ----------------------------------------------------------------

    pub fn find_experiments(&self, file: &[u8]) -> Vec<ExperimentMatch> {
        let needle = b"phoenix-app-access";
        let mut results: Vec<ExperimentMatch> = Vec::new();
        let mut seen_rvas: HashSet<u32> = HashSet::new();

        for sec in &self.pe.sections {
            if !sec.is_readable() {
                continue;
            }
            let sec_data = self.pe.section_data(sec, file);
            let mut pos = 0;
            while pos + needle.len() <= sec_data.len() {
                let Some(rel) = find_bytes(&sec_data[pos..], needle) else {
                    break;
                };
                let idx = pos + rel;

                if idx >= 8 {
                    let p = idx - 8;
                    let pfx = &sec_data[p..p + 8];
                    if pfx[0] == b'2'
                        && pfx[1] == b'0'
                        && pfx[2].is_ascii_digit()
                        && pfx[3].is_ascii_digit()
                        && pfx[4] == b'-'
                        && pfx[5].is_ascii_digit()
                        && pfx[6].is_ascii_digit()
                        && pfx[7] == b'-'
                    {
                        let start = p;
                        let end = find_string_end(sec_data, idx + needle.len());
                        let name =
                            String::from_utf8_lossy(&sec_data[start..end]).to_string();
                        let rva = sec.virtual_address + start as u32;
                        if seen_rvas.insert(rva) {
                            let va = self.pe.image_base + rva as u64;
                            if self.verbose {
                                eprintln!(
                                    "  [dbg] experiment sec={} rva=0x{:X} va=0x{:X} len={} \"{}\"",
                                    sec.name, rva, va, end - start, name
                                );
                            }
                            results.push(ExperimentMatch {
                                name,
                                string_rva: rva,
                                string_va: va,
                                string_len: end - start,
                            });
                        }
                    }
                }
                pos = idx + 1;
            }
        }
        results
    }

    // ----------------------------------------------------------------
    //  Step 2  –  collect all target VAs to search for in .text
    // ----------------------------------------------------------------

    pub fn find_patch_targets(
        &self,
        file: &[u8],
        experiments: &[ExperimentMatch],
    ) -> Vec<PatchTarget> {
        let mut search_targets: Vec<SearchTarget> = Vec::new();

        for (i, exp) in experiments.iter().enumerate() {
            // --- string-slice structs: (ptr, len) pairs ---
            let slice_vas = self.find_string_slice_structs(file, exp);
            if self.verbose {
                eprintln!(
                    "  [dbg] \"{}\" → {} string-slice struct(s)",
                    exp.name,
                    slice_vas.len()
                );
            }
            for va in &slice_vas {
                // LEA to the struct start (pointer field)
                search_targets.push(SearchTarget {
                    va: *va,
                    exp_idx: i,
                    label: "struct",
                });
                // MOV from the length field (struct + 8)
                search_targets.push(SearchTarget {
                    va: *va + 8,
                    exp_idx: i,
                    label: "struct+8",
                });
            }
            // --- direct references to the string bytes ---
            search_targets.push(SearchTarget {
                va: exp.string_va,
                exp_idx: i,
                label: "direct",
            });
        }

        if self.verbose {
            eprintln!(
                "  [dbg] searching .text for {} target VA(s)…",
                search_targets.len()
            );
        }

        // --- single scan of .text ---
        let hits = self.scan_text_for_targets(file, &search_targets);

        if self.verbose {
            eprintln!("  [dbg] {} code reference(s) found", hits.len());
        }

        // --- resolve containing functions via .pdata ---
        let mut targets: Vec<PatchTarget> = Vec::new();
        let mut patched_set: HashSet<u32> = HashSet::new();

        for (code_rva, exp_idx, label) in &hits {
            let exp = &experiments[*exp_idx];
            if let Some(func_rva) =
                self.pe
                    .find_function_start(*code_rva, file, &self.runtime_functions)
            {
                if !patched_set.insert(func_rva) {
                    continue;
                }
                if self.verbose {
                    eprintln!(
                        "  [dbg]   ref via {} at code_rva=0x{:X} → func 0x{:X} ({})",
                        label, code_rva, func_rva, exp.name
                    );
                }
                let already = is_already_patched(file, &self.pe, func_rva);
                targets.push(PatchTarget {
                    experiment_name: exp.name.clone(),
                    function_rva: func_rva,
                    function_va: self.pe.image_base + func_rva as u64,
                    already_patched: already,
                });
            }
        }
        targets
    }

    // ----------------------------------------------------------------
    //  Step 3  –  apply & verify
    // ----------------------------------------------------------------

    pub fn apply(&self, file: &mut [u8], targets: &[PatchTarget]) -> usize {
        let mut count = 0;
        for t in targets {
            if t.already_patched {
                continue;
            }
            if let Some(off) = self.pe.rva_to_offset(t.function_rva) {
                if off + 3 <= file.len() {
                    file[off] = 0xB0;
                    file[off + 1] = 0x01;
                    file[off + 2] = 0xC3;
                    count += 1;
                }
            }
        }
        count
    }

    pub fn verify(&self, file: &[u8], targets: &[PatchTarget]) -> bool {
        targets
            .iter()
            .all(|t| is_already_patched(file, &self.pe, t.function_rva))
    }

    // ----------------------------------------------------------------
    //  Internal helpers
    // ----------------------------------------------------------------

    fn find_string_slice_structs(&self, file: &[u8], exp: &ExperimentMatch) -> Vec<u64> {
        let ptr_bytes = exp.string_va.to_le_bytes();
        let len_bytes = (exp.string_len as u64).to_le_bytes();
        let mut results = Vec::new();

        for sec in &self.pe.sections {
            if !sec.is_readable() {
                continue;
            }
            let sd = self.pe.section_data(sec, file);
            if sd.len() < 16 {
                continue;
            }
            for off in 0..sd.len() - 15 {
                if sd[off..off + 8] == ptr_bytes && sd[off + 8..off + 16] == len_bytes {
                    let rva = sec.virtual_address + off as u32;
                    let va = self.pe.image_base + rva as u64;
                    results.push(va);
                }
            }
        }
        results
    }

    /// Single-pass scan of .text for RIP-relative LEA / MOV instructions
    /// whose computed target matches any VA in `targets`.
    fn scan_text_for_targets(
        &self,
        file: &[u8],
        targets: &[SearchTarget],
    ) -> Vec<(u32, usize, &'static str)> {
        let Some(text) = self.pe.find_section(".text") else {
            return Vec::new();
        };
        let td = self.pe.section_data(text, file);
        let text_rva = text.virtual_address;
        let mut results = Vec::new();

        if td.len() < 7 {
            return results;
        }

        for i in 0..td.len() - 6 {
            let rex = td[i];
            if rex < 0x48 || rex > 0x4F {
                continue;
            }
            let opcode = td[i + 1];
            if opcode != 0x8D && opcode != 0x8B {
                continue;
            }
            let modrm = td[i + 2];
            if modrm & 0xC7 != 0x05 {
                continue;
            }
            let disp = i32::from_le_bytes(td[i + 3..i + 7].try_into().unwrap());
            let instr_rva = text_rva + i as u32;
            let target_rva = (instr_rva as i64 + 7 + disp as i64) as u32;
            let target_va = self.pe.image_base + target_rva as u64;

            for t in targets {
                if target_va == t.va {
                    results.push((instr_rva, t.exp_idx, t.label));
                }
            }
        }
        results
    }
}

// ---- free helpers ----

fn is_already_patched(file: &[u8], pe: &PeInfo, func_rva: u32) -> bool {
    if let Some(off) = pe.rva_to_offset(func_rva) {
        if off + 3 <= file.len() {
            return file[off] == 0xB0 && file[off + 1] == 0x01 && file[off + 2] == 0xC3;
        }
    }
    false
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Walk forward while bytes are lowercase ASCII, dashes, or underscores.
/// Stops at digits (which signal a new `20XX-…` date prefix).
fn find_string_end(data: &[u8], start: usize) -> usize {
    let mut i = start;
    while i < data.len() {
        let b = data[i];
        if b.is_ascii_lowercase() || b == b'-' || b == b'_' {
            i += 1;
        } else {
            break;
        }
    }
    i
}
