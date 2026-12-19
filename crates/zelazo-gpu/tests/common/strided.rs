//! Frames as an external decoder hands them over: planes with padded rows, in reverse order, in one shared buffer.

use std::sync::Arc;

use zelazo_ir::{MediaFit, NodeKey};
use zelazo_layout::Rect;
use zelazo_scene::{Command, MemoryAssets, Op, Part};
use zelazo_theme::Color;
use zelazo_video::{ColorMatrix, FrameBuffer, Orientation, PixelFormat, PlaneLayout, Rotation, VideoFrame};

pub const FORMATS: [PixelFormat; 6] = [
    PixelFormat::Gray8,
    PixelFormat::Nv12,
    PixelFormat::Nv16,
    PixelFormat::I420,
    PixelFormat::I422,
    PixelFormat::I444,
];

pub const MATRICES: [ColorMatrix; 4] = [
    ColorMatrix::Bt601Full,
    ColorMatrix::Bt601Limited,
    ColorMatrix::Bt709Full,
    ColorMatrix::Bt709Limited,
];

pub const TILE: (u32, u32) = (37, 11);

/// Random planes with padded rows, the last plane first, after a few bytes of something else.
pub fn strided_planes(format: PixelFormat, (width, height): (u32, u32), seed: u32) -> (Vec<u8>, Vec<PlaneLayout>) {
    let mut state = seed.wrapping_mul(0x9e37_79b9) | 1;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state >> 24) as u8
    };
    let mut buffer = vec![0xa5_u8; 5];
    let mut layout = Vec::new();
    for index in (0..format.plane_count()).rev() {
        let row = format.row_bytes(index, width);
        let stride = row + 3 * format.texel_bytes(index) + 8;
        layout.push(PlaneLayout {
            offset: buffer.len(),
            stride,
        });
        for _ in 0..format.plane_size(index, width, height).1 {
            // RGBA opaque, as decoders give it, so premultiplied and straight are the same bytes.
            let opaque = format == PixelFormat::Rgba8;
            buffer.extend((0..row).map(|at| if opaque && at % 4 == 3 { 255 } else { next() }));
            buffer.resize(buffer.len() + stride - row, 0x5a);
        }
    }
    layout.reverse();
    (buffer, layout)
}

pub fn strided(format: PixelFormat, size: (u32, u32), matrix: ColorMatrix, seed: u32) -> VideoFrame {
    let (buffer, layout) = strided_planes(format, size, seed);
    let shared: Arc<dyn FrameBuffer> = Arc::new(buffer);
    VideoFrame::from_planes(format, size, shared, &layout)
        .expect("a strided frame")
        .with_matrix(matrix)
}

/// Every format in every matrix at its own size on whole pixels, four tiles to a row.
pub fn every_format() -> (Vec<Command>, MemoryAssets) {
    every_format_as(|format, matrix, seed| strided(format, TILE, matrix, seed))
}

/// Every format in every matrix as `frame` makes it from a format, a matrix and a seed.
pub fn every_format_as(frame: impl FnMut(PixelFormat, ColorMatrix, u32) -> VideoFrame) -> (Vec<Command>, MemoryAssets) {
    every_format_at(TILE, frame)
}

/// `every_format_as` with frames and tiles of `size` (at most 37x11).
pub fn every_format_at(
    size: (u32, u32),
    mut frame: impl FnMut(PixelFormat, ColorMatrix, u32) -> VideoFrame,
) -> (Vec<Command>, MemoryAssets) {
    let mut commands = Vec::new();
    let mut assets = MemoryAssets::default();
    let cases = FORMATS
        .iter()
        .flat_map(|&format| MATRICES.map(|matrix| (format, matrix)));
    for (index, (format, matrix)) in cases.enumerate() {
        let source = format!("{format:?}-{matrix:?}");
        let (column, row) = (index % 4, index / 4);
        let rect = Rect::new(
            2.0 + column as f32 * 40.0,
            2.0 + row as f32 * 13.0,
            size.0 as f32,
            size.1 as f32,
        );
        let op = Op::Video {
            rect,
            source: source.clone(),
            fit: MediaFit::Fill,
            tint: Color::white(),
            sampling: zelazo_ir::Sampling::Linear,
        };
        commands.push(Command::new(NodeKey::new(&source), Part::Fill, None, op));
        assets = assets.with_video(&source, frame(format, matrix, index as u32 + 1));
    }
    (commands, assets)
}

/// Every orientation (a column each) of frames of a few formats (a row each), RGBA from RAM among them, each tile at
/// its shown size; `frame` makes the upright frame of a format and a seed.
pub fn every_orientation_as(mut frame: impl FnMut(PixelFormat, u32) -> VideoFrame) -> (Vec<Command>, MemoryAssets) {
    const SIZE: (u32, u32) = (13, 7);
    let formats = [
        PixelFormat::Nv12,
        PixelFormat::I420,
        PixelFormat::I422,
        PixelFormat::Gray8,
        PixelFormat::Rgba8,
    ];
    let rotations = [
        Rotation::Upright,
        Rotation::Clockwise90,
        Rotation::Clockwise180,
        Rotation::Clockwise270,
    ];
    let orientations = rotations
        .iter()
        .flat_map(|&rotation| [false, true].map(|mirrored| Orientation { rotation, mirrored }));
    let mut commands = Vec::new();
    let mut assets = MemoryAssets::default();
    for (column, orientation) in orientations.enumerate() {
        for (row, &format) in formats.iter().enumerate() {
            let source = format!("{format:?}-{orientation:?}");
            let shown = orientation.displayed(SIZE);
            let rect = Rect::new(
                2.0 + column as f32 * 16.0,
                2.0 + row as f32 * 16.0,
                shown.0 as f32,
                shown.1 as f32,
            );
            let op = Op::Video {
                rect,
                source: source.clone(),
                fit: MediaFit::Fill,
                tint: Color::white(),
                sampling: zelazo_ir::Sampling::Linear,
            };
            commands.push(Command::new(NodeKey::new(&source), Part::Fill, None, op));
            let seed = (column * formats.len() + row) as u32 + 1;
            assets = assets.with_video(&source, frame(format, seed).with_orientation(orientation));
        }
    }
    (commands, assets)
}

/// Every orientation of strided frames in RAM.
pub fn every_orientation() -> (Vec<Command>, MemoryAssets) {
    every_orientation_as(|format, seed| strided(format, (13, 7), ColorMatrix::Bt709Limited, seed))
}

/// Frames of every format (a row each) drawn shrunk to a half, a quarter and an eighth, contained, covering and
/// turned (a column each), so each is sampled from a level; `frame` makes the upright frame of a format, a size and a
/// seed. The contained frame's edge cuts a pixel row, which is drawn where the row's centre is inside.
pub fn every_level_as(
    mut frame: impl FnMut(PixelFormat, (u32, u32), u32) -> VideoFrame,
) -> (Vec<Command>, MemoryAssets) {
    let turned = Orientation::turned(Rotation::Clockwise90).mirrored();
    let columns = [
        ((61, 35), (30.0, 17.0), MediaFit::Fill, Orientation::UPRIGHT),
        ((61, 35), (15.0, 8.0), MediaFit::Fill, Orientation::UPRIGHT),
        ((61, 35), (7.0, 4.0), MediaFit::Fill, Orientation::UPRIGHT),
        ((61, 35), (24.0, 14.0), MediaFit::Contain, Orientation::UPRIGHT),
        ((61, 35), (20.0, 11.0), MediaFit::Cover, Orientation::UPRIGHT),
        ((61, 35), (8.0, 15.0), MediaFit::Fill, turned),
    ];
    let mut commands = Vec::new();
    let mut assets = MemoryAssets::default();
    for (row, &format) in FORMATS.iter().enumerate() {
        for (column, &(size, (width, height), fit, orientation)) in columns.iter().enumerate() {
            let source = format!("{format:?}-{column}");
            let rect = Rect::new(2.0 + column as f32 * 34.0, 2.0 + row as f32 * 20.0, width, height);
            let op = Op::Video {
                rect,
                source: source.clone(),
                fit,
                tint: Color::white(),
                sampling: zelazo_ir::Sampling::Linear,
            };
            commands.push(Command::new(NodeKey::new(&source), Part::Fill, None, op));
            let seed = (row * columns.len() + column) as u32 + 1;
            assets = assets.with_video(&source, frame(format, size, seed).with_orientation(orientation));
        }
    }
    (commands, assets)
}

/// Every level of strided frames in RAM.
pub fn every_level() -> (Vec<Command>, MemoryAssets) {
    every_level_as(|format, size, seed| strided(format, size, ColorMatrix::Bt601Limited, seed))
}
