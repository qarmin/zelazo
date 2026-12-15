mod accuracy;
mod blur;
mod prim;
mod report;
mod shapes;
mod skia;
#[cfg(test)]
mod tests;
mod vello;
mod workarounds;

use std::{fs, path::PathBuf, time::Duration};

use prim::{Backend, Prim};
use skia::Skia;
use vello::Vello;
use vello_cpu::Level;

const COMPARE_BUDGET: Duration = Duration::from_millis(1200);
const LEVEL_BUDGET: Duration = Duration::from_millis(400);

fn out_dir() -> PathBuf {
    let dir = std::env::var_os("SPIKE_OUT").map_or_else(|| PathBuf::from("../../tmp/spikes/vello"), PathBuf::from);
    fs::create_dir_all(&dir).expect("output directory");
    dir
}

fn threads() -> u16 {
    std::env::var("VELLO_THREADS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

pub fn levels() -> Vec<(&'static str, Level)> {
    #[cfg_attr(
        not(any(target_arch = "x86_64", target_arch = "aarch64")),
        allow(unused_variables, unused_mut)
    )]
    let best = Level::new();
    #[cfg_attr(not(any(target_arch = "x86_64", target_arch = "aarch64")), allow(unused_mut))]
    let mut levels = vec![("fallback", Level::fallback())];
    #[cfg(target_arch = "x86_64")]
    {
        levels.extend(best.as_sse2().map(|t| ("sse2", Level::Sse2(t))));
        levels.extend(best.as_sse4_2().map(|t| ("sse4.2", Level::Sse4_2(t))));
        levels.extend(best.as_avx2().map(|t| ("avx2", Level::Avx2(t))));
        levels.extend(best.as_avx512().map(|t| ("avx512", Level::Avx512(t))));
    }
    #[cfg(target_arch = "aarch64")]
    levels.extend(best.as_neon().map(|t| ("neon", Level::Neon(t))));
    levels
}

fn chosen_level() -> Level {
    let wanted = std::env::var("VELLO_LEVEL").ok();
    levels()
        .into_iter()
        .find(|(name, _)| Some(*name) == wanted.as_deref())
        .map_or_else(Level::new, |(_, level)| level)
}

fn compare() {
    let dir = out_dir();
    let (mut skia, mut vello) = (
        Skia::new(),
        Vello::new("vello_cpu", vello::settings(chosen_level(), threads())),
    );
    println!(
        "| primitive | tiny-skia min / median ms | vello_cpu min / median ms | vello / skia | max diff | mean diff | px diff > 2 | self diff skia / vello |"
    );
    println!("|---|---|---|---|---|---|---|---|");
    let mut full: [Vec<u8>; 2] = [Vec::new(), Vec::new()];
    for prim in Prim::ALL {
        let t_skia = report::bench(&mut skia, prim, COMPARE_BUDGET);
        let t_vello = report::bench(&mut vello, prim, COMPARE_BUDGET);
        let supported = skia.draw(prim);
        if prim == Prim::SceneFull {
            full = [skia.pixels().to_vec(), vello.pixels().to_vec()];
        }
        let name = prim.name();
        let vello_png = dir.join(format!("{name}_vello.png"));
        report::write_png(&vello_png, vello.pixels());
        let self_diff = if prim == Prim::SceneDamage {
            let a = report::diff(skia.pixels(), &full[0]);
            let b = report::diff(vello.pixels(), &full[1]);
            format!("{} / {}", a.max, b.max)
        } else {
            "-".into()
        };
        if !supported {
            println!(
                "| {name} | not supported | {:.3} / {:.3} | - | - | - | - | {self_diff} |",
                t_vello.min_ms, t_vello.median_ms
            );
            continue;
        }
        report::write_png(&dir.join(format!("{name}_skia.png")), skia.pixels());
        report::write_png(
            &dir.join(format!("{name}_diff.png")),
            &report::diff_image(skia.pixels(), vello.pixels()),
        );
        let d = report::diff(skia.pixels(), vello.pixels());
        println!(
            "| {name} | {:.3} / {:.3} | {:.3} / {:.3} | {:.2} | {} | {:.4} | {} | {self_diff} |",
            t_skia.min_ms,
            t_skia.median_ms,
            t_vello.min_ms,
            t_vello.median_ms,
            t_vello.min_ms / t_skia.min_ms,
            d.max,
            d.mean,
            d.over_two
        );
    }
}

fn determinism() {
    let all = levels();
    let mut backends: Vec<Vello> = all
        .iter()
        .map(|(name, level)| Vello::new(name, vello::settings(*level, 0)))
        .collect();
    let reference = all.len() - 1;
    println!("reference level: {}", all[reference].0);
    print!("| primitive |");
    for (name, _) in &all {
        print!(" {name} max diff vs {} | {name} ms |", all[reference].0);
    }
    println!();
    println!("|---|{}", "---|".repeat(all.len() * 2));
    for prim in Prim::ALL {
        let mut frames = Vec::new();
        let mut times = Vec::new();
        for backend in &mut backends {
            times.push(report::bench(backend, prim, LEVEL_BUDGET).min_ms);
            frames.push(backend.pixels().to_vec());
        }
        print!("| {} |", prim.name());
        for (frame, ms) in frames.iter().zip(&times) {
            let d = report::diff(frame, &frames[reference]);
            print!(
                " {} (px>0: {}) | {ms:.3} |",
                d.max,
                count_differing(frame, &frames[reference])
            );
        }
        println!();
    }
    let _ = backends.iter().map(Backend::name).count();
}

fn hashes() {
    let (mut skia, mut vello) = (Skia::new(), Vello::new("vello_cpu", vello::settings(Level::new(), 0)));
    let mut per_level: Vec<Vello> = levels()
        .iter()
        .map(|(name, level)| Vello::new(name, vello::settings(*level, 0)))
        .collect();
    println!("arch {}", std::env::consts::ARCH);
    for prim in Prim::ALL {
        let skia_hash = skia.draw(prim).then(|| report::hash(skia.pixels()));
        vello.draw(prim);
        println!(
            "{} skia {:016x} vello {:016x}",
            prim.name(),
            skia_hash.unwrap_or(0),
            report::hash(vello.pixels())
        );
    }
    for prim in Prim::ALL {
        let mut distinct = Vec::new();
        for backend in &mut per_level {
            backend.draw(prim);
            let hash = report::hash(backend.pixels());
            if !distinct.contains(&hash) {
                distinct.push(hash);
            }
        }
        println!(
            "LEVELS {} distinct outputs {} of {}",
            prim.name(),
            distinct.len(),
            per_level.len()
        );
    }
}

fn count_differing(a: &[u8], b: &[u8]) -> usize {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0.iter())
        .filter(|(x, y)| x != y)
        .count()
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("determinism") => determinism(),
        Some("hashes") => hashes(),
        Some("workarounds") => workarounds::run(),
        Some("accuracy") => accuracy::run(&mut [
            &mut Skia::new(),
            &mut Vello::new("vello_cpu", vello::settings(Level::new(), 0)),
        ]),
        Some("compare") | None => compare(),
        Some(other) => {
            eprintln!("unknown mode {other}; use compare or determinism");
            std::process::exit(2);
        }
    }
}
