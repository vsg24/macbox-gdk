//! Small fixed patches to a title's code at known RVAs.

/// Replaces the bytes at `rva` of the image mapped at `base` with
/// `replacement` if `original` is there, before any title thread runs.
/// False if the bytes differ (another build) or the page could not be made
/// writable.
pub fn patch_code(base: u64, rva: u32, original: &[u8], replacement: &[u8]) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if original.len() != replacement.len() {
        return false;
    }
    let at = (base + u64::from(rva)) as *mut u8;
    // SAFETY: an RVA inside the mapped image; read before any change.
    let found = unsafe { std::slice::from_raw_parts(at, original.len()) };
    if found != original {
        return false;
    }
    let mut old = 0;
    // SAFETY: the title's code, writable for the moment of the write.
    unsafe {
        if VirtualProtect(at.cast(), original.len(), PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return false;
        }
        std::ptr::copy_nonoverlapping(replacement.as_ptr(), at, replacement.len());
        VirtualProtect(at.cast(), original.len(), old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), at.cast(), original.len());
    }
    true
}

/// Redirect a checked x86-64 direct call through a nearby absolute jump.
///
/// # Safety
/// The two RVAs must be in the mapped image, no title thread may run yet,
/// and the replacement must have the same calling convention as the target.
pub unsafe fn redirect_direct_call(
    base: usize,
    image_size: usize,
    call_rva: u32,
    target_rva: u32,
    replacement: usize,
) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{
        MEM_RELEASE, PAGE_EXECUTE_READ, VirtualFree, VirtualProtect,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    let site = base + call_rva as usize;
    let call = |target: usize| {
        let displacement = i32::try_from(target as i64 - (site + 5) as i64).ok()?;
        let mut bytes = [0xe8; 5];
        bytes[1..].copy_from_slice(&displacement.to_le_bytes());
        Some(bytes)
    };
    let Some(original) = call(base + target_rva as usize) else {
        return false;
    };
    let Ok(page) = crate::tls::near_image(base, image_size, 4096) else {
        return false;
    };
    // An indirect jump through the address stored immediately after it.
    let mut relay = [0u8; 14];
    relay[..2].copy_from_slice(&[0xff, 0x25]);
    relay[6..].copy_from_slice(&replacement.to_le_bytes());
    // SAFETY: this is our fresh writable page, then executable after the copy.
    let ready = unsafe {
        std::ptr::copy_nonoverlapping(relay.as_ptr(), page, relay.len());
        let mut old = 0;
        VirtualProtect(page.cast(), 4096, PAGE_EXECUTE_READ, &mut old) != 0
            && FlushInstructionCache(GetCurrentProcess(), page.cast(), relay.len()) != 0
    };
    if ready
        && call(page as usize).is_some_and(|new| patch_code(base as u64, call_rva, &original, &new))
    {
        return true;
    }
    // SAFETY: the patch never used the page, so it remains ours to release.
    unsafe { VirtualFree(page.cast(), 0, MEM_RELEASE) };
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree,
    };

    #[test]
    fn checked_direct_call_can_reach_a_host_function() {
        extern "system" fn replacement() -> u32 {
            22
        }

        // sub rsp, 40; call original; add rsp, 40; ret
        // original: mov eax, 11; ret
        let image: [u8; 20] = [
            0x48, 0x83, 0xec, 0x28, 0xe8, 5, 0, 0, 0, 0x48, 0x83, 0xc4, 0x28, 0xc3, 0xb8, 11, 0, 0,
            0, 0xc3,
        ];
        // SAFETY: the synthetic code has a single Win64 entry and uses only its own stack.
        unsafe {
            let code = VirtualAlloc(
                std::ptr::null(),
                4096,
                MEM_RESERVE | MEM_COMMIT,
                PAGE_EXECUTE_READWRITE,
            );
            assert!(!code.is_null());
            std::ptr::copy_nonoverlapping(image.as_ptr(), code.cast(), image.len());
            let execute: extern "system" fn() -> u32 = std::mem::transmute(code);
            assert_eq!(execute(), 11);
            let host = replacement as *const () as usize;
            assert!(!redirect_direct_call(code as usize, 4096, 4, 13, host));
            assert_eq!(execute(), 11);
            assert!(redirect_direct_call(code as usize, 4096, 4, 14, host));
            assert_eq!(execute(), 22);
            let relative = std::ptr::read_unaligned(code.cast::<u8>().add(5).cast::<i32>());
            let relay = code.cast::<u8>().add(9).wrapping_offset(relative as isize);
            VirtualFree(relay.cast(), 0, MEM_RELEASE);
            VirtualFree(code, 0, MEM_RELEASE);
        }
    }
}
