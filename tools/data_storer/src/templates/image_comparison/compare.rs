use super::{
    AppError, Area, AtomicUsize, COMPENSATION_RADIUS, Compensated, Difference, HashSet, ItemV1, MAX_DECODE_BYTES,
    MAX_REGIONS, MIN_CLUSTER_PIXELS, NonZeroUsize, Ordering, Outcome, Path, RgbaImage, Size, SpecV1, TILE, VecDeque,
    bad, decode_image, fs, image_path, thread,
};

pub(super) fn compare_all(spec: &SpecV1, files_dir: &Path) -> Result<Vec<Outcome>, AppError> {
    let next = AtomicUsize::new(0);
    let workers = thread::available_parallelism()
        .map_or(1, NonZeroUsize::get)
        .min(spec.items.len());
    let mut done: Vec<(usize, Result<Outcome, AppError>)> = thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = spec.items.get(index) else {
                            break done;
                        };
                        done.push((index, compare_item(item, files_dir, spec.tolerance)));
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().unwrap_or_default())
            .collect()
    });
    if done.len() != spec.items.len() {
        return Err(bad("image comparison failed unexpectedly".to_owned()));
    }
    done.sort_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, outcome)| outcome).collect()
}

pub(super) fn compare_item(item: &ItemV1, files_dir: &Path, tolerance: u8) -> Result<Outcome, AppError> {
    let path = |raw: &str| image_path(files_dir, raw).map_err(bad);
    let outcome = match (&item.before, &item.after) {
        (Some(before), Some(after)) => compare_pair(&path(before)?, &path(after)?, tolerance),
        (None, Some(after)) => dimensions(&path(after)?).map(Outcome::Added),
        (Some(before), None) => dimensions(&path(before)?).map(Outcome::Removed),
        (None, None) => Ok(Outcome::Failed),
    };
    outcome.map_err(|error| bad(format!("item {:?}: {error}", item.name)))
}

pub(super) fn compare_pair(before: &Path, after: &Path, tolerance: u8) -> Result<Outcome, AppError> {
    let read = |path: &Path| fs::read(path).map_err(|error| bad(format!("{}: {error}", path.display())));
    if read(before)? == read(after)? {
        return dimensions(after).map(Outcome::Identical);
    }
    let (before_image, after_image) = (decode(before)?, decode(after)?);
    let (before_size, after_size) = (size_of(&before_image), size_of(&after_image));
    if before_size != after_size {
        return Ok(Outcome::Resized {
            before: before_size,
            after: after_size,
        });
    }
    Ok(difference(&before_image, &after_image, tolerance).map_or(Outcome::Identical(after_size), Outcome::Changed))
}

pub(super) fn dimensions(path: &Path) -> Result<Size, AppError> {
    let bytes =
        imagia::read_file(path, MAX_DECODE_BYTES).map_err(|error| bad(format!("{}: {error}", path.display())))?;
    imagia::info(&bytes)
        .map(|info| Size {
            width: info.width,
            height: info.height,
        })
        .map_err(|error| bad(format!("{}: {error}", path.display())))
}

pub(super) fn decode(path: &Path) -> Result<RgbaImage, AppError> {
    let failed = |error: &dyn std::fmt::Display| bad(format!("{}: {error}", path.display()));
    let image = decode_image(path).map_err(|error| failed(&error))?;
    let (width, height) = (image.width(), image.height());
    RgbaImage::from_rgba8(width, height, image.into_rgba8()).ok_or_else(|| failed(&"inconsistent pixel data"))
}

pub(super) fn size_of(image: &RgbaImage) -> Size {
    Size {
        width: image.width(),
        height: image.height(),
    }
}

#[expect(clippy::cast_precision_loss, reason = "pixel counts far below 2^52")]
pub(super) fn difference(before: &RgbaImage, after: &RgbaImage, tolerance: u8) -> Option<Difference> {
    let size = size_of(after);
    let mut changed: Vec<(u32, u32)> = Vec::new();
    let (mut max_delta, mut changed_delta, mut total_delta) = (0_u8, 0_u64, 0_u64);
    for ((x, y, new), old) in after.enumerate_pixels().zip(before.pixels()) {
        let delta = old.iter().zip(new).map(|(a, b)| a.abs_diff(b)).max().unwrap_or(0);
        total_delta += u64::from(delta);
        max_delta = max_delta.max(delta);
        if delta > tolerance {
            changed.push((x, y));
            changed_delta += u64::from(delta);
        }
    }
    let pixels = changed.len() as u64;
    if pixels == 0 {
        return None;
    }
    let regions = regions_of(size, &changed);
    let area = regions.iter().copied().reduce(Area::union)?;
    let image_pixels = u64::from(size.width) * u64::from(size.height);
    let kept = compensate(before, after, tolerance, &changed);
    let kept_regions = regions_of(size, &kept);
    Some(Difference {
        size,
        pixels,
        share: pixels as f64 / image_pixels as f64,
        max_delta,
        mean_delta: changed_delta as f64 / pixels as f64,
        mean_error: total_delta as f64 / image_pixels as f64,
        area,
        region_count: regions.len(),
        regions: regions.into_iter().take(MAX_REGIONS).collect(),
        compensated: Compensated {
            pixels: kept.len() as u64,
            share: kept.len() as f64 / image_pixels as f64,
            area: kept_regions.iter().copied().reduce(Area::union),
            region_count: kept_regions.len(),
            regions: kept_regions.into_iter().take(MAX_REGIONS).collect(),
        },
    })
}

/// The regions of the changed pixels, the largest first.
pub(super) fn regions_of(size: Size, pixels: &[(u32, u32)]) -> Vec<Area> {
    let tiles_wide = size.width.div_ceil(TILE);
    let tiles_high = size.height.div_ceil(TILE);
    let mut tiles: Vec<Option<Area>> = vec![None; (tiles_wide * tiles_high) as usize];
    for &(x, y) in pixels {
        if let Some(tile) = tiles.get_mut(((y / TILE) * tiles_wide + x / TILE) as usize) {
            *tile = Some(tile.map_or(Area::pixel(x, y), |area| area.union(Area::pixel(x, y))));
        }
    }
    let mut regions = connected_regions(&tiles, tiles_wide, tiles_high);
    regions.sort_by_key(|region| std::cmp::Reverse(region.pixels()));
    regions
}

/// Whether every channel of `color` lies within the range of `image`'s pixels around (x, y), widened by `tolerance`.
pub(super) fn within_neighbourhood(color: [u8; 4], image: &RgbaImage, x: u32, y: u32, tolerance: u8) -> bool {
    let (mut low, mut high) = ([u8::MAX; 4], [u8::MIN; 4]);
    for ny in y.saturating_sub(COMPENSATION_RADIUS)..=(y + COMPENSATION_RADIUS).min(image.height() - 1) {
        for nx in x.saturating_sub(COMPENSATION_RADIUS)..=(x + COMPENSATION_RADIUS).min(image.width() - 1) {
            for ((low, high), value) in low.iter_mut().zip(high.iter_mut()).zip(image.get_pixel(nx, ny)) {
                *low = (*low).min(value);
                *high = (*high).max(value);
            }
        }
    }
    color.iter().zip(low.iter().zip(&high)).all(|(&value, (&low, &high))| {
        value >= low.saturating_sub(tolerance) && value <= high.saturating_add(tolerance)
    })
}

/// The changed pixels left after the compensation (see `COMPENSATION_RADIUS`).
pub(super) fn compensate(
    before: &RgbaImage,
    after: &RgbaImage,
    tolerance: u8,
    changed: &[(u32, u32)],
) -> Vec<(u32, u32)> {
    let width = after.width();
    let mut kept: HashSet<(u32, u32)> = changed
        .iter()
        .copied()
        .filter(|&(x, y)| {
            !(within_neighbourhood(after.get_pixel(x, y), before, x, y, tolerance)
                && within_neighbourhood(before.get_pixel(x, y), after, x, y, tolerance))
        })
        .collect();
    let mut seen: HashSet<(u32, u32)> = HashSet::new();
    let mut noise = Vec::new();
    let mut ordered: Vec<(u32, u32)> = kept.iter().copied().collect();
    ordered.sort_unstable_by_key(|&(x, y)| (y, x));
    for start in ordered {
        if !seen.insert(start) {
            continue;
        }
        let mut cluster = vec![start];
        let mut queue = VecDeque::from([start]);
        while let Some((x, y)) = queue.pop_front() {
            for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let (Some(nx), Some(ny)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) else {
                    continue;
                };
                if nx < width && kept.contains(&(nx, ny)) && seen.insert((nx, ny)) {
                    cluster.push((nx, ny));
                    queue.push_back((nx, ny));
                }
            }
        }
        if cluster.len() < MIN_CLUSTER_PIXELS {
            noise.extend(cluster);
        }
    }
    for pixel in noise {
        kept.remove(&pixel);
    }
    let mut kept: Vec<(u32, u32)> = kept.into_iter().collect();
    kept.sort_unstable_by_key(|&(x, y)| (y, x));
    kept
}

// Changed tiles touching each other (also diagonally) form one region.
pub(super) fn connected_regions(tiles: &[Option<Area>], tiles_wide: u32, tiles_high: u32) -> Vec<Area> {
    let mut visited = vec![false; tiles.len()];
    let mut regions = Vec::new();
    for start in 0..tiles.len() {
        if visited.get(start) != Some(&false) || tiles.get(start).copied().flatten().is_none() {
            continue;
        }
        let mut region: Option<Area> = None;
        let mut queue = VecDeque::from([start]);
        if let Some(seen) = visited.get_mut(start) {
            *seen = true;
        }
        while let Some(index) = queue.pop_front() {
            let Some(Some(area)) = tiles.get(index).copied() else {
                continue;
            };
            region = Some(region.map_or(area, |region| region.union(area)));
            let (x, y) = ((index as u32) % tiles_wide, (index as u32) / tiles_wide);
            for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let (Some(nx), Some(ny)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) else {
                    continue;
                };
                if nx >= tiles_wide || ny >= tiles_high {
                    continue;
                }
                let neighbour = (ny * tiles_wide + nx) as usize;
                if tiles.get(neighbour).copied().flatten().is_some()
                    && let Some(seen) = visited.get_mut(neighbour)
                    && !*seen
                {
                    *seen = true;
                    queue.push_back(neighbour);
                }
            }
        }
        regions.extend(region);
    }
    regions
}
