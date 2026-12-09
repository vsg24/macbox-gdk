//! Read-only driver-seat detection for the local keyboard driving profile.
//!
//! The layout comes from LarpCity's GPL-3.0 vehicle reader, itself adapted
//! from TrustNo1's Darner. See `docs/provenance.md` for the source revision.

#[cfg(windows)]
use std::sync::OnceLock;

use super::Seat;

#[cfg(windows)]
#[path = "gameinput_vehicle_camera.rs"]
mod camera;

const FRONTEND_ACTIVE: usize = 0x0984_8c01;
const USER_PAUSE: usize = 0x0abb_e2e0;
const MENU_PAUSE: usize = 0x0abb_e2e1;
const SYSTEM_PAUSE: usize = 0x0744_6278;
const LOCAL_PLAYER: usize = 0x0ab5_6e38;
const PED_COMP_STRIDE: usize = 0x0abb_eecc;
const PED_COMP_MAP: usize = 0x0abb_eed8;
const PED_COMP_POOLS: usize = 0x0abb_eee8;
const PED_POOL: usize = 0x0abb_6918;
const ENTITY_POOL_PED: usize = 0x0abb_e7d8;
const VEHICLE_REGISTRY: usize = 0x0abb_f3b0 + 2 * 0x238;
const MIN_IMAGE_SIZE: usize = VEHICLE_REGISTRY + 0x78;

const ENTITY_TYPE: usize = 0x30;
const ENTITY_HANDLE: usize = 0x9c;
const PED: u8 = 3;
const VEHICLE: u8 = 2;
const ENTITY_INDEX_MASK: u32 = 0x0001_ffff;

#[cfg(windows)]
static IMAGE_BASE: OnceLock<usize> = OnceLock::new();

fn matches_profile(hash: &str, expected: &str, image_size: usize) -> bool {
    expected.len() == 64 && hash.eq_ignore_ascii_case(expected) && image_size >= MIN_IMAGE_SIZE
}

/// Selects the seat reader only for the exact executable in the local profile.
#[cfg(windows)]
pub fn configure_vehicle_controls(hash: &str, image: &gdk_loader::LoadedImage) {
    let Ok(expected) = std::env::var("MACBOX_DRIVING_BUILD") else {
        return;
    };
    let expected = expected.trim();
    if matches!(expected, "" | "0") {
        return;
    }
    if !matches_profile(hash, expected, image.info().size_of_image as usize) {
        tracing::warn!("keyboard driving profile does not match this executable");
        return;
    }
    let _ = IMAGE_BASE.set(image.base());
    if super::pc_keymap_enabled() {
        super::prompts::configure(image);
        camera::configure(image);
    }
    tracing::info!("automatic keyboard driving enabled for this build");
}

trait Memory {
    fn read<const N: usize>(&self, address: usize) -> Option<[u8; N]>;
}

#[cfg(windows)]
struct ProcessMemory(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Memory for ProcessMemory {
    fn read<const N: usize>(&self, address: usize) -> Option<[u8; N]> {
        use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;

        let mut bytes = [0; N];
        let mut read = 0;
        // SAFETY: the OS checks the source range. Our destination lives for
        // the call and has space for exactly N bytes, even if the read fails.
        let ok = unsafe {
            ReadProcessMemory(
                self.0,
                address as _,
                bytes.as_mut_ptr().cast(),
                N,
                &mut read,
            )
        };
        (ok != 0 && read == N).then_some(bytes)
    }
}

#[cfg(windows)]
pub(super) fn seat() -> Seat {
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    IMAGE_BASE.get().map_or(Seat::Regular, |&base| {
        // SAFETY: this just obtains the current-process pseudo handle.
        let memory = ProcessMemory(unsafe { GetCurrentProcess() });
        SeatReader { base, memory }.seat().unwrap_or_default()
    })
}

struct SeatReader<M> {
    base: usize,
    memory: M,
}

impl<M: Memory> SeatReader<M> {
    fn byte(&self, address: usize) -> Option<u8> {
        Some(self.memory.read::<1>(address)?[0])
    }

    fn word(&self, address: usize) -> Option<u32> {
        Some(u32::from_le_bytes(self.memory.read(address)?))
    }

    fn wide(&self, address: usize) -> Option<usize> {
        Some(u64::from_le_bytes(self.memory.read(address)?) as usize)
    }

    fn ptr(&self, address: usize, alignment: usize) -> Option<usize> {
        let value = self.wide(address)?;
        (value >= 0x1_0000 && value >> 47 == 0 && value.is_multiple_of(alignment)).then_some(value)
    }

    fn seat(&self) -> Option<Seat> {
        for flag in [FRONTEND_ACTIVE, USER_PAUSE, MENU_PAUSE, SYSTEM_PAUSE] {
            if self.byte(self.base + flag)? != 0 {
                return Some(Seat::Regular);
            }
        }
        let player = self.ptr(self.base + LOCAL_PLAYER, 4)?;
        if self.byte(player + ENTITY_TYPE)? != PED {
            return Some(Seat::Regular);
        }
        let handle = self.word(player + ENTITY_HANDLE)?;
        let vehicle = self.player_vehicle(handle)?;
        if self.driver_entity(vehicle)? != player {
            return Some(Seat::Regular);
        }
        let model = self.ptr((vehicle & !0xf) + 0x20, 4)?;
        if self.byte(model + 0x99)? & 7 != 5 {
            return None;
        }
        let model_type = self.word(model + 0x1dc)?;
        Some(if matches!(model_type, 1 | 5 | 6) {
            Seat::Pilot
        } else {
            Seat::Driver
        })
    }

    fn player_vehicle(&self, handle: u32) -> Option<usize> {
        if handle & 0x003e_0000 != 0x0006_0000 {
            return None;
        }
        let stride = self.word(self.base + PED_COMP_STRIDE)? as usize;
        let map = self.ptr(self.base + PED_COMP_MAP, 2)?;
        let pools = self.ptr(self.base + PED_COMP_POOLS, 4)?;
        for (id, flags, mask, offset) in [(0x47, 0x10, 0x20, 0x898), (0x46, 0xdb2, 1, 0xda0)] {
            if let Some((comp, size)) = self.component(handle, stride, map, pools, id)
                && size >= offset + 8
                && self
                    .byte(comp + flags)
                    .is_some_and(|value| value & mask != 0)
                && let Some(vehicle) = self.ptr(comp + offset, 4)
                && self.byte(vehicle + ENTITY_TYPE) == Some(VEHICLE)
            {
                return Some(vehicle);
            }
        }
        None
    }

    fn driver_entity(&self, vehicle: usize) -> Option<usize> {
        let handle = self.word(vehicle + ENTITY_HANDLE)?;
        if handle & 0x003e_0000 != 0x0004_0000 {
            return None;
        }
        let registry = self.base + VEHICLE_REGISTRY;
        let stride = self.word(registry + 0x14)? as usize;
        let id = self.byte(registry + 0x77)? as usize;
        if id == 0xff {
            return None;
        }
        let map = self.ptr(registry + 0x20, 2)?;
        let pools = self.ptr(registry + 0x30, 4)?;
        let (seat, size) = self.component(handle, stride, map, pools, id)?;
        if size <= 0x40 {
            return None;
        }
        let driver = self.byte(seat + 0x40)? as usize;
        let offset = 0x84 + driver * 4;
        if driver > 15 || size < offset + 4 {
            return None;
        }
        self.ped_from_pool(self.word(seat + offset)?)
    }

    fn component(
        &self,
        handle: u32,
        stride: usize,
        map: usize,
        pools: usize,
        id: usize,
    ) -> Option<(usize, usize)> {
        let index = entity_index(handle)?;
        if stride > 512 || id >= stride {
            return None;
        }
        let slot = u16::from_le_bytes(self.memory.read(map + (index * stride + id) * 2)?);
        if slot == u16::MAX {
            return None;
        }
        let pool = self.ptr(pools + id * 16, 4)?;
        let size = self.wide(pools + id * 16 + 8)?;
        if !(1..=0x4_0000).contains(&size) {
            return None;
        }
        Some((pool + usize::from(slot) * size, size))
    }

    fn ped_from_pool(&self, handle: u32) -> Option<usize> {
        let index = entity_index(handle)?;
        let pool = self
            .ptr(self.base + PED_POOL, 4)
            .or_else(|| self.ptr(self.base + ENTITY_POOL_PED, 4))?;
        let storage = self.ptr(pool, 4)?;
        let size = self.word(pool + 8)? as usize;
        let flags = self.ptr(pool + 0x28, 4)?;
        let occupied = self.word(pool + 0x30)?;
        if occupied == 0 || !(1..=0x4_0000).contains(&size) {
            return None;
        }
        let flag = self.word(flags + index * 4)?;
        if flag & occupied != occupied || flag & 0x07fe_0000 != handle & 0xfffe_0000 {
            return None;
        }
        let ped = storage + index * size;
        (self.byte(ped + ENTITY_TYPE) == Some(PED)).then_some(ped)
    }
}

fn entity_index(handle: u32) -> Option<usize> {
    let index = handle & ENTITY_INDEX_MASK;
    (index != ENTITY_INDEX_MASK).then_some(index as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Fixture(BTreeMap<usize, u8>);

    impl Fixture {
        fn write(&mut self, address: usize, bytes: impl AsRef<[u8]>) {
            for (offset, byte) in bytes.as_ref().iter().copied().enumerate() {
                self.0.insert(address + offset, byte);
            }
        }
    }

    impl Memory for Fixture {
        fn read<const N: usize>(&self, address: usize) -> Option<[u8; N]> {
            let mut out = [0; N];
            for (offset, byte) in out.iter_mut().enumerate() {
                *byte = *self.0.get(&(address + offset))?;
            }
            Some(out)
        }
    }

    #[cfg(windows)]
    #[test]
    fn process_reader_handles_unaligned_and_unmapped_addresses() {
        use windows_sys::Win32::System::Threading::GetCurrentProcess;

        let bytes = [1_u8, 2, 3, 4, 5];
        // SAFETY: this just obtains the current-process pseudo handle.
        let memory = ProcessMemory(unsafe { GetCurrentProcess() });
        assert_eq!(memory.read(bytes.as_ptr() as usize + 1), Some([2, 3, 4, 5]));
        assert_eq!(memory.read::<4>(1), None);
    }

    #[test]
    fn profile_requires_the_full_fingerprint_and_enough_image_space() {
        let expected = "ab".repeat(32);
        assert!(matches_profile(
            &expected,
            &expected.to_uppercase(),
            MIN_IMAGE_SIZE
        ));
        assert!(!matches_profile(&expected, &expected[..16], MIN_IMAGE_SIZE));
        assert!(!matches_profile(
            &"ac".repeat(32),
            &expected,
            MIN_IMAGE_SIZE
        ));
        assert!(!matches_profile(&expected, &expected, MIN_IMAGE_SIZE - 1));
    }

    #[test]
    fn seat_reader_checks_occupancy_seat_owner_model_and_pause() {
        const BASE: usize = 0x1000_0000;
        const PED_POOL_HEADER: usize = 0x0001_0000;
        const PED_FLAGS: usize = 0x0001_1000;
        const PLAYER: usize = 0x0001_3000;
        const VEH: usize = 0x0001_5000;
        const MODEL: usize = 0x0001_6000;
        const PED_MAP: usize = 0x0001_7000;
        const PED_POOLS: usize = 0x0001_8000;
        const PED_VEHICLE_COMP: usize = 0x0001_9000;
        const VEH_MAP: usize = 0x0001_a000;
        const VEH_POOLS: usize = 0x0001_b000;
        const VEH_SEATS: usize = 0x0001_c000;
        let player_handle: u32 = 0x60001;
        let vehicle_handle: u32 = 0x40001;
        let mut reader = SeatReader {
            base: BASE,
            memory: Fixture::default(),
        };
        let f = &mut reader.memory;
        for flag in [FRONTEND_ACTIVE, USER_PAUSE, MENU_PAUSE, SYSTEM_PAUSE] {
            f.write(BASE + flag, [0]);
        }
        f.write(BASE + LOCAL_PLAYER, PLAYER.to_le_bytes());
        f.write(PLAYER + ENTITY_TYPE, [PED]);
        f.write(PLAYER + ENTITY_HANDLE, player_handle.to_le_bytes());
        f.write(BASE + PED_COMP_STRIDE, 0x50_u32.to_le_bytes());
        f.write(BASE + PED_COMP_MAP, PED_MAP.to_le_bytes());
        f.write(BASE + PED_COMP_POOLS, PED_POOLS.to_le_bytes());
        f.write(PED_MAP + (0x50 + 0x47) * 2, 0_u16.to_le_bytes());
        f.write(PED_POOLS + 0x47 * 16, PED_VEHICLE_COMP.to_le_bytes());
        f.write(PED_POOLS + 0x47 * 16 + 8, 0x1000_u64.to_le_bytes());
        f.write(PED_VEHICLE_COMP + 0x10, [0x20]);
        f.write(PED_VEHICLE_COMP + 0x898, VEH.to_le_bytes());
        f.write(VEH + ENTITY_TYPE, [VEHICLE]);
        f.write(VEH + ENTITY_HANDLE, vehicle_handle.to_le_bytes());
        f.write(VEH + 0x20, MODEL.to_le_bytes());
        f.write(MODEL + 0x99, [5]);
        f.write(MODEL + 0x1dc, 0_u32.to_le_bytes());
        let registry = BASE + VEHICLE_REGISTRY;
        f.write(registry + 0x14, 4_u32.to_le_bytes());
        f.write(registry + 0x77, [3]);
        f.write(registry + 0x20, VEH_MAP.to_le_bytes());
        f.write(registry + 0x30, VEH_POOLS.to_le_bytes());
        f.write(VEH_MAP + (4 + 3) * 2, 0_u16.to_le_bytes());
        f.write(VEH_POOLS + 3 * 16, VEH_SEATS.to_le_bytes());
        f.write(VEH_POOLS + 3 * 16 + 8, 0x100_u64.to_le_bytes());
        f.write(VEH_SEATS + 0x40, [1]);
        f.write(VEH_SEATS + 0x88, player_handle.to_le_bytes());
        f.write(BASE + PED_POOL, PED_POOL_HEADER.to_le_bytes());
        f.write(PED_POOL_HEADER, (PLAYER - 0x1000).to_le_bytes());
        f.write(PED_POOL_HEADER + 8, 0x1000_u32.to_le_bytes());
        f.write(PED_POOL_HEADER + 0x28, PED_FLAGS.to_le_bytes());
        f.write(PED_POOL_HEADER + 0x30, 0x8000_0000_u32.to_le_bytes());
        f.write(PED_FLAGS + 4, (0x8000_0000 | player_handle).to_le_bytes());

        assert_eq!(reader.seat(), Some(Seat::Driver));
        reader.memory.write(BASE + MENU_PAUSE, [1]);
        assert_eq!(reader.seat(), Some(Seat::Regular));
        reader.memory.write(BASE + MENU_PAUSE, [0]);
        reader.memory.write(MODEL + 0x1dc, 5_u32.to_le_bytes());
        assert_eq!(reader.seat(), Some(Seat::Pilot));
        reader.memory.write(MODEL + 0x1dc, 0_u32.to_le_bytes());

        let other_ped = player_handle + 1;
        reader.memory.write(PLAYER + 0x1000 + ENTITY_TYPE, [PED]);
        reader
            .memory
            .write(PED_FLAGS + 8, (0x8000_0000 | other_ped).to_le_bytes());
        reader
            .memory
            .write(VEH_SEATS + 0x88, other_ped.to_le_bytes());
        assert_eq!(reader.seat(), Some(Seat::Regular));
        reader
            .memory
            .write(VEH_SEATS + 0x88, player_handle.to_le_bytes());
        reader.memory.write(PED_VEHICLE_COMP + 0x10, [0]);
        assert_ne!(reader.seat(), Some(Seat::Driver));
    }
}
