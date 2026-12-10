# MacBox GDK on Apple Silicon macOS

MacBox GDK runs Xbox Series X|S (GDK) executables on Apple Silicon Macs under Rosetta 2 + patched x86_64 CrossOver Wine, translating D3D12.X directly to **Apple Metal** (`MACBOX_GPU=metal`) or via Apple's D3DMetal (`MACBOX_GPU=d3d12`).

## Setup

Run `./setup.sh` from the repository root on macOS 15+ (Apple Silicon):
1. Installs required build tools via Homebrew (`rustup`, `llvm`, `lld`, `mingw-w64`, `bison`, `flex`, `pkgconf`).
2. Installs the pinned Rust toolchain and `x86_64-pc-windows-gnullvm` target.
3. Builds x86_64 dependencies (`tools/macos/build-deps.sh`) and patched CrossOver Wine (`tools/macos/build-crossover-wine.sh`) with SDL2 controller support and the compatibility patches in `tools/macos/patches/` (virtual-memory fixes, `NtQueryDirectoryObject` restart-byte fix, skipping the WASAPI CoreAudio event timer for polling streams, following the macOS default audio output device on live device switches, and bounds-checking long DWARF symbol names in `dbghelp.dll`).
4. Extracts `D3DMetal.framework` (and `libmetalirconverter.dylib`) from Apple's Game Porting Toolkit `.dmg`.
5. Signs Wine's launchers ad hoc, including the preloader when present, because MetalFX temporal upscaling needs a process with a valid code signature. The macOS launcher also repairs missing signatures on MacBox-managed Wine builds.
6. Builds `gdk-run.exe`.

To verify the CoreAudio timer patch, run `tools/macos/tests/coreaudio-event-timer.sh`
with MinGW-w64 installed and a default audio output device available. Set
`WINE` to test a specific CrossOver executable. Pass `--expect-unpatched` to
check the original timer counts on an unpatched CrossOver 26.3.0 runtime.

## Running a GDK Executable

`tools/macos/run.sh` defaults to `MACBOX_GPU=metal`, builds `target/metal` automatically if missing or outdated, wires `MACBOX_METAL_DLL`, `MACBOX_MSC_LIB`, `WINEDLLPATH`, and `MACBOX_METAL_CACHE`, sets Apple Silicon RDNA2/D3D12.X compatibility defaults, keeps the default Wine prefix outside the repository (`~/Library/Caches/macbox-gdk/wineprefix`), and converts POSIX `/...` paths in arguments and `MACBOX_*` variables to Wine `Z:\...` paths:

```bash
# Default (Series S profile, native Metal)
tools/macos/run.sh run --execute /path/to/your/gdk-title/your_title.exe

# Series X profile
tools/macos/run.sh run --execute /path/to/your/gdk-title/your_title.exe --console series-x
```

To rebuild the native Metal bridge manually:

```bash
sh tools/macos/metal-bridge.sh target/metal tools/macos/gnullvm-cc.sh
```

This builds `target/metal/x86_64-unix/macbox_metal.so` and `target/metal/x86_64-windows/macbox_metal.dll`. If you invoke `gdk-run.exe` directly under Wine without `tools/macos/run.sh`, set `MACBOX_GPU=metal`, `WINEDLLPATH=/path/to/target/metal`, `MACBOX_METAL_DLL=Z:\path\to\target\metal\x86_64-windows\macbox_metal.dll`, and `MACBOX_MSC_LIB=/path/to/libmetalirconverter.dylib`.

## Key Environment Variables

| Variable | Effect |
|---|---|
| `MACBOX_GPU=metal` | Use the native Metal backend (`tools/macos/run.sh` default; set `d3d12` for D3DMetal) |
| `MACBOX_BCPACK_TABLES=<file>` | Optional override path for BCPack constant tables (defaults to bundled format tables) |
| `MACBOX_CACHE_DIR=<dir>` | Override shader/pipeline cache directory (must be outside this repository) |
| `MACBOX_SKIP_PIPELINES=<hash,...>` | Leave out pipelines that use these shaders (16-digit hashes), e.g. to drop an effect that renders wrongly. A workaround, not a fix |
| `MACBOX_DATA_DIR=<dir>` | Override persistent save-data directory (must be outside this repository) |
| `MACBOX_FAULT_TRACKING=0\|1` | Write-watch page tracking (`tools/macos/run.sh` defaults to `1` on macOS 27+ and `0` on macOS 26.x, where Rosetta cannot resume cross-page 32-byte AVX stores) |
| `MACBOX_NMT_PAGES=<rules>` | Fewer guarded pages via staged copy tracking: `count`, `copies`, `views`, `heaps` (picture risk), or `1` = `count,copies,views`. `tools/macos/run.sh` defaults to `1` with fault tracking on (macOS 27+) and the Metal backend; `0`/`off` guards everything as before |
| `MACBOX_FIDELITYFX_SPATIAL=0` | Disable the native MetalFX stand-in and run the title's own FidelityFX binaries (`DeserializeComputePipelineStateX` currently returns `E_NOTIMPL`; use `MACBOX_FIDELITYFX_METALFX` to choose the upscaler mode) |
| `MACBOX_FIDELITYFX_METALFX=temporal\|spatial\|bilinear` | Select the MetalFX upscaler backend (`temporal` default: `MTLFXTemporalScaler` with Halton jitter; `spatial`: `MTLFXSpatialScaler`; `bilinear`: compute fallback). Temporal needs Wine's loader to have a valid code signature, which `setup.sh` gives it. Without one the bridge uses the spatial scaler and says why, but the title still jitters its frames for temporal, so the image shimmers until `./setup.sh` is run or `spatial` is set |
| `MACBOX_METALFX_SHARPNESS=<0..1>` | Optional perceptual RCAS post-upscale sharpening strength (default `0`, or title-requested sharpness when non-zero) |
| `MACBOX_METAL_STRETCH=1` | Stretch presented frame to fill the drawable instead of aspect-preserving letterboxing |
| `MACBOX_METAL_RETINA=0` | Keep the Metal layer at scale 1 instead of the window's screen scale (by default the drawable matches the window's pixels on Retina displays, so the picture is not upscaled again by the system) |
| `MACBOX_COMPUTE_BUDGET_MS=<ms>` | Live-gameplay per-frame wait budget for newly compiled compute pipelines (adaptive default: `100` ms on first use when `<= 8` pipelines are queued, dropping to `20` ms during bursts or on repeat frames; setting this fixes an exact budget) |
| `MACBOX_GRAPHICS_BUDGET_MS=<ms>` | Live-gameplay per-frame wait budget for newly compiled graphics pipelines (adaptive default: `80` ms on first use when `<= 8` pipelines are queued, dropping to `12` ms during bursts or on repeat frames; setting this fixes an exact budget) |
| `MACBOX_WINDOW_MAX=<WxH>` | Maximum initial window size (e.g. `1280x720`) |
| `MACBOX_FULLSCREEN=1` | Show the title in a borderless window covering the whole display (the one under the pointer at launch, or the one `MACBOX_WINDOW_SECONDARY` names); moved to another display, it covers that one. `MACBOX_WINDOW_MAX` is then ignored. The title's render resolution is unchanged; upscaling and frame generation output at the display's size (`./macbox.sh --fullscreen`) |
| `MACBOX_PRESENT_PLANE=<n>` | Override presented swapchain plane index (Series S multi-plane defaults to plane `0`) |
| `MACBOX_PRESENT_COMPOSITE=0\|1` | Force overlay plane compositing off or on (Series S defaults to `1`) |
| `MACBOX_SCREEN_PASS_WAIT=<sec>` | Wait budget in seconds for full-screen pipelines (default `15`, `0` disables) |
| `MACBOX_BVH_BUILDER=0\|1` | Toggle ray-tracing BVH builder execution (`tools/macos/run.sh` defaults to `1`) |
| `MACBOX_TITLE_ARGV=1` | Give the title `argv` = its exe plus the arguments after `--`, in place of MacBox's own command line |
| `MACBOX_PACKAGE_OVERLAY=<dir>` | Opt-in read-only overlay directory layered in front of virtual `G:` drive |
| `MACBOX_METAL_STATS=1\|2\|3` | Hardware Metal profiler (`1`: counters, `2`: GPU pass timings, `3`: per-pipeline compute timing). At any level, a `metal frame times` line every 5 s lists each frame's present-to-present time in ms; the `metal frame summary` line always carries their p50/p95/p99, maximum and count over 100 ms |
| `MACBOX_METAL_FRAME_TRACE=1` | Log per-present CPU work, pending pipeline requests, and cumulative Metal archive counters |
| `MACBOX_METAL_AMORTIZE_VIEW_PRUNE=1` | Sweep a large placed-texture descriptor cache shard again only after it grows. Frame summaries with Metal stats report the sweep count and combined CPU milliseconds spent sweeping per rendered frame. Off by default; `tools/macos/run.sh` turns it on. |
| `MACBOX_METAL_CLEAN_VERIFY=1\|alternate` | Check previously zero texture pages against zero bytes before computing their hash, and skip upload planning after unchanged rechecks of fully initialized views. `alternate` repeats 30-second off/on/on/off blocks from the first presentation. A summary with `fast_verify_frames` between zero and `verify_frames` spans a transition. `tools/macos/run.sh` sets `1`. |
| `MACBOX_METAL_FPS_OVERLAY=0` | Disable the Metal present FPS HUD overlay |
| `MACBOX_METAL_CACHE=<dir>` | Override sharded `MTLBinaryArchive` cache directory |
| `MACBOX_SKIP_CACHE_PRUNE=1` | Skip startup cleanup of abandoned GPU archiver work, temporary Metal archives, and archive variants older than seven days. The cleanup keeps the newest variant and defers while an archive writer is running. |
| `MACBOX_METAL_ARCHIVE_WRITE=0\\|1` | Read existing pipeline archives without writing new ones (`0`), or allow writes (`1`). `tools/macos/run.sh` defaults to `0` with Wine from an installed CrossOver app bundle. Metal IR caching stays enabled. |
| `MACBOX_METAL_NO_CACHE=1` | Disable the MacBox Metal disk cache |
| `MACBOX_METAL_SERIAL_COMPUTE=0\|direct\|pipeline\|1` | Compute encoder sync mode (default `0`: concurrent, only the title's barriers order dispatches; `direct`: also a barrier on direct compute pipeline switches; `pipeline`: a barrier on every compute pipeline switch; `1`: strict serial) |
| `MACBOX_METAL_PER_CB_RESIDENCY=0` | Attach `MTLResidencySet` to `MTLCommandQueue` instead of per command buffer via `useResidencySet:` (default per-CB) |
| `MACBOX_PHYSICAL_MAP_STATS=0\|1` | `1`: log a `physical section mapping` line per XMem physical-page section every 5 s while the title maps pages: MiB mapped now, peak and ever mapped, and how many 64 MiB and 256 MiB chunks hold a mapped page now and at peak (default `0`). |
| `MACBOX_METAL_RT_COMPRESS=1` | Omit speculative `MTLTextureUsageShaderWrite` on pure render targets so Apple7–9 GPUs retain lossless TBDR render-target compression |
| `MACBOX_METAL_FAST_IR=nobounds\|nan\|0\|1\|2\|3` | Metal Shader Converter instrumentation level (`tools/macos/run.sh` defaults to `nobounds`: drops per-load bounds checks while keeping NaN-to-zero and position invariance; `nan` (the bridge's default when unset, also `3`) keeps the bounds checks; `1` drops loop-yield / redundant bounds checks while keeping LOD clamps, position invariance, and coherent views) |
| `MACBOX_METAL_BOUNDS_SHADERS=<hash>[,<hash>...]\|*` | Compute shaders (the first 16 hex digits of the BLAKE3 hash of the title's shader container) that keep the converter's bounds checks at any `MACBOX_METAL_FAST_IR` level, for programs that read past a buffer's end and need D3D12's zeros there; `*` = every compute shader |
| `MACBOX_TRANSLATE_CLZERO=0\|1` | Toggle PE load-time translation of AMD `clzero` clear loops on hosts without `CLZERO` (auto-enabled on Rosetta / non-AMD hosts) |
| `MACBOX_REWRITE_TRAPS=0` | Keep emulating trapped AMD-only instructions instead of rewriting each site at its first trap (`monitorx`, `mwaitx`, `rdpru`, single `clwb`, `insertq`; default on) |
| `MACBOX_FAST_MATH=0\|1` | Toggle fast-math lowering in `gdk-shader` (`tools/macos/run.sh` defaults to `1`) |
| `MACBOX_FAST_FLUSH=0\|1` | Skip redundant 32-bit denormal flushes in `gdk-shader` (`tools/macos/run.sh` defaults to `1`) |
| `MACBOX_SHADER_CLEAN=0\|1` | Toggle IR cleanup passes in `gdk-shader` (`tools/macos/run.sh` defaults to `1`) |
| `MACBOX_UAV_SIZE_LEVEL0=0\|1` | Query mip level 0 for writable image dimensions on Metal (`tools/macos/run.sh` defaults to `1`) |
| `MACBOX_AUDIO_FOLLOW_DEFAULT=0` | Pin CoreAudio render streams to the startup `AudioDeviceID` (`kAudioUnitSubType_HALOutput`) instead of following macOS default output changes (`kAudioUnitSubType_DefaultOutput`) |
| `MACBOX_EFFICIENCY_MODE=1` | Keep Windows process power throttling (`PROCESS_POWER_THROTTLING_EXECUTION_SPEED`) instead of opting out of it at startup |
| `MACBOX_PROCESS_PRIORITY=normal\|0` | Keep normal Windows process priority instead of raising it to `ABOVE_NORMAL_PRIORITY_CLASS` |
| `MACBOX_APU_ASYNC=0` | Decode `XApu` Opus commands on the calling thread instead of the default pool of 4 workers, sharded by stream (`MACBOX_APU_WORKERS=<n>` sets the worker count, at most 8) |
| `MACBOX_DSP_ASYNC=0` | Compute `XDsp` mono convolutions on the calling thread instead of the default dedicated DSP worker |
| `MACBOX_AUDIO_PRIORITY=0` | Don't raise audio threads to `THREAD_PRIORITY_HIGHEST` or promote them in macOS scheduling (QoS `USER_INTERACTIVE` for every audio thread, or `THREAD_PRECEDENCE_POLICY` where macOS refuses the QoS request, as it does for Wine threads; plus `THREAD_TIME_CONSTRAINT_POLICY` for the threads that drive `XApu`/`XDsp`) |
| `MACBOX_AUDIO_RT=0` | Keep the audio priority boost but skip `THREAD_TIME_CONSTRAINT_POLICY` (real-time scheduling) for the threads that drive `XApu`/`XDsp` |
| `MACBOX_AUDIO_DIAG=1` | Log, every 2.5 s, the audio mixer rate (`XApuGetResultCount` calls per second), Opus and DSP timings, and whether audio threads were promoted |
| `MACBOX_WALK_PARTIAL=auto\|all\|<hashes>` | Opt-in partial wave64 walk opening for cross-lane reads when a full exact walk fails |
| `MACBOX_TEXTURE_BACK=0\|1` | Copy GPU-written water height/displacement textures back to CPU memory so water physics works (`tools/macos/run.sh` defaults to `1`) |
| `MACBOX_MOUSE_PAD=0\|1` | Native AppKit mouse-to-gamepad look (`Click window` to capture & hide cursor, `LMB` = RT, `RMB` = LT, `Scroll` = LB/RB, `Esc` / `F8` releases; default `1`) |
| `MACBOX_MOUSE_SENS=<float>` | Mouse look sensitivity multiplier (default `1.5` for PC controls and `1.0` for legacy). Values below `0.1` use the older scale where `0.025` equals `1.0`. |
| `MACBOX_KEYS=<spec>` | Timed key presses (`<sec>:<Key>[:<hold_sec>],...`, e.g. `16:Enter:0.4`) |
| `MACBOX_LOG=<level>` | Log verbosity (`warn`, `info`, `debug`) |
| `MACBOX_DIAGNOSTICS=1` | Build `tools/macos/run.sh` with the `diagnostics` Cargo feature |

## Controllers & Keyboard/Mouse

Wine is built with SDL2 (`tools/macos/build-deps.sh`). Wireless Xbox controllers work out of the box. For DualShock 4 / DualSense controllers, if HID input conflicts with SDL2, disable hidraw in the Wine prefix registry (`HKLM\System\CurrentControlSet\Services\WineBus` → `DisableHidraw = 1`).

A Wine built without SDL2 (on macOS, only the IOHID bus) lists a DualSense as a plain HID gamepad, and XInput then has no pad. MacBox reads DualSense and DualSense Edge pads through HID itself in that case: an XInput slot with no pad takes the next such pad (cross A, circle B, square X, triangle Y, options Menu, create and the touchpad View; no rumble). `MACBOX_HID_PADS=0` turns this off.

The default `pc` keymap uses **Classic PC**. Choose **Modern PC** in **F10 → Controls** for the prior MacBox layout. Click inside the game window to capture the mouse. **F10**, **F8**, **Option+Esc**, or switching away releases it. **F9** toggles the Metal performance HUD and **Option+Enter** toggles borderless mode.

| Classic PC | Keys |
| --- | --- |
| Move or steer | W, A, S, D |
| Camera and aim | Mouse movement |
| Shoot and aim | Left and right mouse buttons, or X and Z |
| Sprint, jump and crouch | Shift, Space and Ctrl |
| Confirm, cancel and melee | Enter, Backspace and B |
| Interact or enter and exit a vehicle | F or E |
| Item wheel and next panel | Tab and Tab + middle click |
| Cover and look behind | Q or middle click, and C |
| Focus and phone | Caps Lock and T |
| D-pad and weapon cycling | Arrows and scroll wheel |
| Map and pause | M or V, and Esc or P |

**F10** opens the controls editor. Pick a preset or edit the bindings and mouse options, then choose **Save**. You can enter several keys separated by commas or use `none` to unbind an action. Binding changes create a Custom profile and take effect when saved. Import and export share the controls only. The launcher stores them in `~/.config/macbox-gdk/controls.ini` (or `$XDG_CONFIG_HOME/macbox-gdk/controls.ini`). Set `MACBOX_CONTROLS_FILE` to use a different file.

- **Input modes.** With `mode = auto`, moving the captured mouse or pressing a key takes over from the controller immediately. A new controller input can take over again. `mnk` uses only mouse and keyboard, and `pad` uses only the controller. `MACBOX_CONTROLS` overrides this setting.
- **Mouse options.** Set `mouse_sensitivity`, `mouse_deadzone`, `invert_y`, and `invert_wheel`. The default PC sensitivity is `1.5`. MacBox uses AppKit relative motion on Metal and Raw Input on Win32. The game receives mouse look as a virtual right stick, so its own aim-assist rules still apply. Short PC button presses can be retained for up to 100 ms.
- **Puzzle sticks.** Hold Mouse4 for left-stick drag or R/Mouse5 for right-stick drag. Move the mouse to position the stick, then release to center it. Rebind `left_stick_drag` and `right_stick_drag` or adjust `stick_drag_range`.
- **Ground vehicles.** With the local build profile, W accelerates, S brakes or reverses, A/D steer, Space applies the handbrake, and Shift/Ctrl lean. G sounds the horn, Q opens the radio/vehicle menu, and H toggles headlights. Walking controls return automatically after leaving the seat. Set `keyboard_driving = 0` to use the usual PC mapping or `vehicle_auto_center = 0` to hold the vehicle camera where you move it.
- **Aircraft.** In the pilot's seat, W/S control throttle, A/D control the rudder, I/K and Num8/Num5 change pitch, and J/L and Num4/Num6 roll. Num+/Num− are alternate throttle keys and Num7/Num9 are alternate rudder keys. Space/Num0 fire and G toggles landing gear. Set `flight_mouse = 1` for mouse pitch and roll.
- **Keycap prompts.** On the supported build, `prompts = auto` uses keyboard labels when no controller is detected at startup or the input mode is `mnk`. Set `prompts = keys` to force keycaps or `prompts = pad` for gamepad icons. Relaunch after changing the bindings or prompt mode to refresh in-game labels.

Vehicle controls and keycap prompts use the local executable profile. The macOS launcher reads the full BLAKE3 fingerprint from `~/.config/macbox-gdk/driving-build.txt` (or `$XDG_CONFIG_HOME/macbox-gdk/driving-build.txt`). Set `MACBOX_DRIVING_BUILD=0` to disable the local profile for a launch.

The `legacy` layout uses these bindings:
- **Left stick:** `W` / `A` / `S` / `D`
- **Right stick (camera/aim):** Click inside the game window to capture & hide the cursor for native relative mouse-look (`Esc`, `F8`, or losing focus releases), or `I` / `J` / `K` / `L`
- **Triggers:** `Right Click` / `Z` (LT), `Left Click` / `C` (RT)
- **Shoulders:** `Scroll Up` / `Q` (LB), `Scroll Down` / `E` (RB)
- **Buttons:** `Space` / `Enter` (A), `Esc` / `Backspace` (B), `X` (X), `Y` (Y), `F` / `H` (LS / RS), `Tab` (Menu), `V` (View), Arrow keys (D-pad)

## Running Tests Under Wine

```bash
# Host-native unit tests and static asset/compliance policy
cargo test --workspace
cargo xtask policy

# Synthetic Metal GPU backend tests under Wine
tools/macos/test-metal.sh
```

The Metal test runner requires the local bridge, Wine, a shader compiler and Apple's Metal Shader Converter. It checks the full test count and reports missing hardware cases as failures. Set `WINE` for a custom Wine build. Its launchers, including the preloader when present, need valid code signatures. An ad hoc signature with `codesign -f -s -` is enough. For a separately installed toolkit, set `DXC_LIB` and `MACBOX_MSC_LIB` to its compiler and converter libraries.

To check Wine's NT object-directory enumeration under Rosetta, run the synthetic probe:

```bash
tools/macos/tests/query-directory.sh
```

The probe checks continuation, end-of-directory, and restart when the Windows x64 caller leaves a nonzero padding byte next to the restart flag.
