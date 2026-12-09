//! Optional follow-camera hold for the same local build as vehicle controls.
//! Adapted from LarpCity's GPL-3.0 vehicle auto-center implementation.

use std::sync::OnceLock;

use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use super::{Memory, ProcessMemory, Seat};

const CALL: u32 = 0x007c_5ee1;
const UPDATE: u32 = 0x00b6_9900;
type Update = unsafe extern "system" fn(usize, usize) -> usize;
static ORIGINAL: OnceLock<Update> = OnceLock::new();

pub(super) fn configure(image: &gdk_loader::LoadedImage) {
    let code_contains = |rva: u32, len: u32| {
        image.info().sections.iter().any(|section| {
            section.characteristics & 0x2000_0000 != 0
                && rva
                    .checked_sub(section.rva)
                    .and_then(|offset| offset.checked_add(len))
                    .is_some_and(|end| end <= section.virtual_size.max(section.file_size))
        })
    };
    if !code_contains(CALL, 5) || !code_contains(UPDATE, 1) {
        return;
    }
    let base = image.base();
    // SAFETY: these are verified code addresses for the matching executable,
    // before title execution. The wrapper uses the original call's ABI.
    let original = unsafe { std::mem::transmute::<usize, Update>(base + UPDATE as usize) };
    if ORIGINAL.set(original).is_err() {
        return;
    }
    let installed = unsafe {
        gdk_loader::redirect_direct_call(
            base,
            image.info().size_of_image as usize,
            CALL,
            UPDATE,
            update as *const () as usize,
        )
    };
    if !installed {
        tracing::warn!("vehicle camera call did not match the local profile");
    }
}

unsafe extern "system" fn update(camera: usize, flag: usize) -> usize {
    let Some(original) = ORIGINAL.get() else {
        return 0;
    };
    let angles = (flag & 0xff == 0
        && !super::super::controls::current().vehicle_auto_center
        && matches!(super::seat(), Seat::Driver | Seat::Pilot))
    .then(|| Camera::read(camera))
    .flatten();
    // SAFETY: forwards the original title arguments to the same function.
    let result = unsafe { original(camera, flag) };
    if let Some(camera) = angles {
        camera.restore();
    }
    result
}

struct Camera {
    address: usize,
    heading: f32,
    pitch: f32,
    memory: ProcessMemory,
}

impl Camera {
    fn read(address: usize) -> Option<Self> {
        if !(0x10000..(1usize << 47)).contains(&address) {
            return None;
        }
        // SAFETY: obtains the current-process pseudo handle.
        let memory = ProcessMemory(unsafe { GetCurrentProcess() });
        let ptr = |offset| {
            let at = usize::from_le_bytes(memory.read(address + offset)?);
            (at >= 0x10000 && at >> 47 == 0).then_some(at)
        };
        let heading = f32::from_le_bytes(memory.read(ptr(0xd8)?)?);
        let pitch = f32::from_le_bytes(memory.read(ptr(0xe0)?)?);
        (heading.is_finite() && pitch.is_finite()).then_some(Self {
            address,
            heading,
            pitch,
            memory,
        })
    }

    fn restore(&self) {
        let out = [self.heading, self.pitch, 0.0, 0.0];
        let pointer = self
            .memory
            .read(self.address + 0xe8)
            .map(usize::from_le_bytes);
        if let Some(pointer) = pointer.filter(|&p| p >= 0x10000 && p >> 47 == 0) {
            self.write(pointer, &out);
        }
        self.write(self.address + 0xf0, &out);
        self.spring(0x48, 0.0);
        self.spring(0x64, 0.0);
        self.spring(0x80, self.heading);
        self.spring(0x9c, self.pitch);
        self.write(self.address + 0x178, &[0.0]);
    }

    fn spring(&self, offset: usize, angle: f32) {
        for (field, value) in [(0x04, angle), (0x10, angle), (0x18, 1.0)] {
            self.write(self.address + offset + field, &[value]);
        }
    }

    fn write(&self, address: usize, values: &[f32]) {
        // SAFETY: the OS validates the output range. The input is a live slice.
        unsafe {
            WriteProcessMemory(
                self.memory.0,
                address as _,
                values.as_ptr().cast(),
                size_of_val(values),
                std::ptr::null_mut(),
            );
        }
    }
}
