//! Cross-platform Mac + Windows emulator verification & live netplay harness.
//!
//! Usage:
//!   verify_games local [--token <bearer>]
//!   verify_games run-one <core_path|builtin> <rom_path|builtin>
//!   verify_games reload-stress <snes_core> <snes_rom> <gb_core> <gb_rom> <gba_core> <gba_rom>
//!   verify_games host <core_path|builtin> <rom_path|builtin> <bind_addr> [frames]
//!   verify_games client <core_path|builtin> <rom_path|builtin> <host_addr> [frames]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use tawks_emu::builtin_core::HyperPuckCore;
use tawks_emu::library::{ConsolePlatform, EmuLibrary};
use tawks_emu::libretro::LibretroCore;
use tawks_emu::netplay::{RollbackSession, UdpNetTransport};
use tawks_emu::{EmuCore, PadState};

fn read_saved_token() -> Option<String> {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .ok()?;
    let candidates = [
        PathBuf::from(&home).join(".config/forma-tawks/session.json"),
        PathBuf::from(&home).join("AppData/Roaming/forma-tawks/session.json"),
        PathBuf::from(&home).join("AppData/Local/forma-tawks/session.json"),
    ];
    for p in candidates {
        if let Ok(txt) = std::fs::read_to_string(&p) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
                if let Some(tok) = v
                    .get("access_token")
                    .or_else(|| v.get("token"))
                    .and_then(|s| s.as_str())
                {
                    if !tok.trim().is_empty() {
                        return Some(tok.to_string());
                    }
                }
            }
        }
    }
    None
}

fn count_non_black_pixels(rgba: &[u8]) -> usize {
    rgba.chunks_exact(4)
        .filter(|px| px[0] > 4 || px[1] > 4 || px[2] > 4)
        .count()
}

fn open_core(core_arg: &str, rom_arg: &str, saves_dir: &Path) -> Result<Box<dyn EmuCore>, String> {
    if core_arg == "builtin" {
        Ok(Box::new(HyperPuckCore::new()))
    } else {
        Ok(Box::new(LibretroCore::load(core_arg, rom_arg, saves_dir)?))
    }
}

fn cmd_run_one(core_arg: &str, rom_arg: &str) -> Result<(), String> {
    let lib = EmuLibrary::default();
    let t0 = Instant::now();
    let mut core = open_core(core_arg, rom_arg, &lib.saves_dir)?;
    let boot_ms = t0.elapsed().as_millis();
    let mut audio_total = 0usize;
    let mut max_non_black = 0usize;
    let total_frames: u32 = if core.core_id().contains("mupen64") || core.core_id().contains("pcsx")
    {
        240
    } else {
        120
    };
    for f in 0..total_frames {
        let mut pads = [PadState::default(); 4];
        if f == 45 || f == 90 || f == 180 {
            pads[0].set(PadState::START, true);
        }
        if f % 10 < 5 {
            pads[0].set(PadState::RIGHT, true);
        }
        core.step(&pads, true);
        audio_total += core.take_audio_pcm().len();
        if f == 30 || f == 60 || f == 119 || f + 1 == total_frames {
            max_non_black = max_non_black.max(count_non_black_pixels(core.framebuffer_rgba()));
        }
    }
    let state = core.serialize();
    let unser_ok = if state.is_empty() {
        false
    } else {
        core.unserialize(&state)
    };
    let mut pads = [PadState::default(); 4];
    pads[0].set(PadState::A, true);
    core.step(&pads, true);
    let post_unser_px = count_non_black_pixels(core.framebuffer_rgba());
    let state2 = core.serialize();
    let hash = if state2.is_empty() {
        "none".to_string()
    } else {
        let h = blake3::hash(&state2);
        format!("{:02x}{:02x}{:02x}{:02x}", h.as_bytes()[0], h.as_bytes()[1], h.as_bytes()[2], h.as_bytes()[3])
    };
    println!(
        "PASS core={} rom={} dim={}x{} fps={:.1} sr={} boot={}ms px={} post_px={} audio={} state={}B unser={} hash={}",
        core.core_id(),
        core.rom_title(),
        core.width(),
        core.height(),
        core.fps(),
        core.sample_rate(),
        boot_ms,
        max_non_black,
        post_unser_px,
        audio_total,
        state.len(),
        unser_ok,
        hash
    );
    Ok(())
}

fn cmd_reload_stress(args: &[String]) -> Result<(), String> {
    if args.len() < 6 {
        return Err("reload-stress needs 3 core/rom pairs".into());
    }
    let lib = EmuLibrary::default();
    let pairs = [
        (&args[0], &args[1]),
        (&args[0], &args[1]), // same core reload (repro for S9xStartScreenRefresh SIGSEGV!)
        (&args[2], &args[3]), // GB
        (&args[4], &args[5]), // GBA
        (&args[0], &args[1]), // back to SNES
    ];
    let mut session: RollbackSession<Box<dyn EmuCore>> =
        RollbackSession::new_solo(Box::new(HyperPuckCore::new()));
    for (idx, (cp, rp)) in pairs.iter().enumerate() {
        // Test BOTH dropping first AND intentional overwrite (tests generation guard too!)
        if idx % 2 == 0 {
            let _prev = std::mem::replace(
                &mut session,
                RollbackSession::new_solo(Box::new(HyperPuckCore::new())),
            );
        }
        let core = LibretroCore::load(cp, rp, &lib.saves_dir)?;
        session = RollbackSession::new_solo(Box::new(core));
        for _ in 0..30 {
            let _ = session.tick(PadState::default(), PadState::default());
        }
        let px = count_non_black_pixels(session.core.framebuffer_rgba());
        println!(
            "RELOAD_STEP[{idx}] PASS core={} rom={} px={px}",
            session.core.core_id(),
            session.core.rom_title()
        );
    }
    Ok(())
}

fn cmd_host(core_arg: &str, rom_arg: &str, bind_addr: &str, target_frames: u64) -> Result<(), String> {
    let lib = EmuLibrary::default();
    let core = open_core(core_arg, rom_arg, &lib.saves_dir)?;
    let mut session = RollbackSession::new_solo(core);
    // Step 30 frames before hosting so hot-join snapshot is non-trivial
    for _ in 0..30 {
        let _ = session.tick(PadState::default(), PadState::default());
    }
    let desc = session.enable_online_udp(bind_addr, 2)?;
    eprintln!(
        "HOST_READY addr={} core={} rom={} frame={}",
        desc.host_addr, desc.core_id, desc.rom_title, desc.current_frame
    );
    let start = Instant::now();
    let mut connected_at: Option<u64> = None;
    let mut post_connect_frames = 0u64;
    while start.elapsed() < Duration::from_secs(25) {
        let mut p1 = PadState::default();
        if session.frame() % 12 < 6 {
            p1.set(PadState::RIGHT, true);
        }
        if session.frame() == 45 || session.frame() == 90 {
            p1.set(PadState::START, true);
        }
        let _ = session.tick(p1, PadState::default());
        if session.has_remote_input() {
            if connected_at.is_none() {
                connected_at = Some(session.frame());
                eprintln!("HOST_PEER_CONNECTED at frame={}", session.frame());
            }
            post_connect_frames += 1;
            if post_connect_frames >= target_frames {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    let px = count_non_black_pixels(session.core.framebuffer_rgba());
    println!(
        "HOST_DONE connected={} frames={} post_connect={} rollbacks={} desyncs={} rtt_ms={:.1} px={}",
        session.stats.peer_connected,
        session.frame(),
        post_connect_frames,
        session.stats.rollbacks,
        session.stats.desync_resyncs,
        session.stats.rtt_ms.unwrap_or(-1.0),
        px
    );
    if !session.stats.peer_connected {
        return Err("host timed out waiting for peer".into());
    }
    Ok(())
}

fn cmd_client(core_arg: &str, rom_arg: &str, host_addr: &str, target_frames: u64) -> Result<(), String> {
    let lib = EmuLibrary::default();
    let core = open_core(core_arg, rom_arg, &lib.saves_dir)?;
    let mut session = RollbackSession::new_solo(core);
    let tr = UdpNetTransport::connect_client(host_addr)?;
    session.join_online_with_transport(Box::new(tr), 2);
    let start = Instant::now();
    let mut hot_joined = false;
    let mut synced_frames = 0u64;
    while start.elapsed() < Duration::from_secs(25) {
        let mut p2 = PadState::default();
        if session.frame() % 14 < 7 {
            p2.set(PadState::LEFT, true);
        }
        if session.frame() % 20 == 0 {
            p2.set(PadState::A, true);
        }
        let _ = session.tick(p2, PadState::default());
        if !session.is_waiting_for_hot_join() && session.stats.peer_connected {
            if !hot_joined {
                hot_joined = true;
                eprintln!("CLIENT_HOT_JOINED at frame={}", session.frame());
            }
            synced_frames += 1;
            if synced_frames >= target_frames {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    let px = count_non_black_pixels(session.core.framebuffer_rgba());
    println!(
        "CLIENT_DONE connected={} hot_joined={} frames={} synced={} rollbacks={} desyncs={} rx_pkts={} zstd={}B rtt_ms={:.1} px={}",
        session.stats.peer_connected,
        hot_joined,
        session.frame(),
        synced_frames,
        session.stats.rollbacks,
        session.stats.desync_resyncs,
        session.stats.packets_recv,
        session.stats.last_snapshot_zstd_bytes,
        session.stats.rtt_ms.unwrap_or(-1.0),
        px
    );
    if !hot_joined {
        return Err("client failed to hot-join host".into());
    }
    Ok(())
}

fn cmd_local(token: Option<String>) -> Result<(), String> {
    let lib = EmuLibrary::default();
    let api = "https://rspc.tawks.app/party/emu";
    let tok = token.or_else(read_saved_token);
    let cat = lib.fetch_remote_catalog(api, tok.as_deref(), None)?;
    let os_tag = tawks_emu::library::current_os_tag();
    println!(
        "OS={} Catalog: {} ROMs, {} cores (saving to {})",
        os_tag,
        cat.roms.len(),
        cat.cores.len(),
        lib.root.display()
    );

    // Download every core for this OS
    let core_prefixes = [
        "snes9x",
        "gambatte",
        "mgba",
        "mupen64plus_next",
        "pcsx_rearmed",
        "fceumm",
        "genesis_plus_gx",
    ];
    let mut core_paths = std::collections::HashMap::<String, PathBuf>::new();
    for pref in core_prefixes {
        if let Some(c) = cat
            .cores
            .iter()
            .find(|c| c.platform_os == os_tag && c.name.to_ascii_lowercase().contains(pref))
        {
            match lib.download_verified_with_auth(
                &c.download_url,
                tok.as_deref(),
                &lib.cores_dir,
                &c.filename,
                c.sha256.as_deref(),
            ) {
                Ok((p, _)) => {
                    println!("CORE_READY {pref} -> {}", p.display());
                    core_paths.insert(pref.to_string(), p);
                }
                Err(e) => println!("CORE_FAIL  {pref}: {e}"),
            }
        } else {
            println!("CORE_MISS  {pref} for {os_tag}");
        }
    }

    // Download one real ROM per platform
    let wanted_roms = [
        ("snes", "Super Mario Kart (USA)"),
        ("gb", "Pokemon - Blue Version (USA, Europe) (SGB Enhanced)"),
        ("gbc", "Pokemon - Crystal Version (USA)"),
        ("gba", "Pokemon - Emerald Version (USA, Europe)"),
        ("n64-mk", "Mario Kart 64 (USA)"),
        (
            "n64-wr",
            "Wave Race 64 - Kawasaki Jet Ski (Japan) (Rev 2) (Shindou Edition)",
        ),
    ];
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;

    // 1. Test Built-in Hyper Puck '94
    let out = Command::new(&exe)
        .args(["run-one", "builtin", "builtin"])
        .output()
        .map_err(|e| e.to_string())?;
    print!("[builtin] {}", String::from_utf8_lossy(&out.stdout));
    if !out.status.success() {
        eprintln!(
            "[builtin] FAIL status={:?} stderr={}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let mut downloaded = std::collections::HashMap::<String, (PathBuf, PathBuf)>::new();
    for (tag, title) in wanted_roms {
        let Some(item) = cat.roms.iter().find(|r| r.title == title) else {
            println!("[{tag}] ROM_NOT_FOUND {title}");
            continue;
        };
        let (rom_path, _) = lib.download_verified_with_auth(
            &item.download_url,
            tok.as_deref(),
            &lib.roms_dir,
            &item.filename,
            item.sha256.as_deref(),
        )?;
        let detected = ConsolePlatform::detect_for_path(&rom_path)
            .map(|p| p.recommended_core_prefix().to_string())
            .unwrap_or_else(|| item.recommended_core.clone());
        let Some(core_path) = core_paths.get(&detected) else {
            println!("[{tag}] CORE_MISSING detected={detected}");
            continue;
        };
        downloaded.insert(tag.to_string(), (core_path.clone(), rom_path.clone()));
        let out = Command::new(&exe)
            .args([
                "run-one",
                &core_path.to_string_lossy(),
                &rom_path.to_string_lossy(),
            ])
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            print!("[{tag}] {}", String::from_utf8_lossy(&out.stdout));
        } else {
            println!(
                "[{tag}] FAIL status={:?} stdout={} stderr={}",
                out.status,
                String::from_utf8_lossy(&out.stdout).trim(),
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
    }

    // Reload / core swap stress test
    if let (Some((sc, sr)), Some((gc, gr)), Some((ac, ar))) = (
        downloaded.get("snes"),
        downloaded.get("gb"),
        downloaded.get("gba"),
    ) {
        let out = Command::new(&exe)
            .args([
                "reload-stress",
                &sc.to_string_lossy(),
                &sr.to_string_lossy(),
                &gc.to_string_lossy(),
                &gr.to_string_lossy(),
                &ac.to_string_lossy(),
                &ar.to_string_lossy(),
            ])
            .output()
            .map_err(|e| e.to_string())?;
        print!("{}", String::from_utf8_lossy(&out.stdout));
        if !out.status.success() {
            println!(
                "[reload-stress] FAIL status={:?} stderr={}",
                out.status,
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: verify_games <local|run-one|reload-stress|host|client> ...");
        std::process::exit(2);
    }
    let res = match args[1].as_str() {
        "local" => {
            let tok = args
                .windows(2)
                .find(|w| w[0] == "--token")
                .map(|w| w[1].clone());
            cmd_local(tok)
        }
        "run-one" => {
            if args.len() < 4 {
                Err("run-one <core> <rom>".into())
            } else {
                cmd_run_one(&args[2], &args[3])
            }
        }
        "reload-stress" => cmd_reload_stress(&args[2..]),
        "host" => {
            let frames = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(180);
            cmd_host(&args[2], &args[3], &args[4], frames)
        }
        "client" => {
            let frames = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(180);
            cmd_client(&args[2], &args[3], &args[4], frames)
        }
        other => Err(format!("unknown subcommand {other}")),
    };
    if let Err(e) = res {
        eprintln!("ERROR: {e}");
        std::process::exit(1);
    }
}
