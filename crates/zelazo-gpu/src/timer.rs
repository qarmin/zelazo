//! GPU time of a frame from two timestamps the GPU writes around its commands, read back frames later without
//! waiting for the GPU.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use wgpu::{BufferAsyncError, CommandEncoder, Device, Features, Queue};

/// Frames whose timestamps may be on their way back at once; a frame finding none free is not measured.
const SLOTS: u32 = 3;
const TIMESTAMP_BYTES: u64 = 8;
const PAIR_BYTES: u64 = 2 * TIMESTAMP_BYTES;

/// The features a device needs for `GpuTimer`.
pub const TIMER_FEATURES: Features = Features::TIMESTAMP_QUERY.union(Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);

enum Slot {
    Free,
    /// Its first timestamp is in an encoder that may still be dropped unsubmitted.
    Encoding,
    Mapping {
        frame: u64,
        mapped: Receiver<Result<(), BufferAsyncError>>,
    },
}

/// The frame whose first timestamp is written; `GpuTimer::end` takes it.
#[must_use]
pub struct Timing(u32);

/// A frame whose timestamps are resolved; `GpuTimer::submitted` takes it once its encoder is submitted.
#[must_use]
pub struct Timed(u32);

/// Measures how long the GPU spends on the commands of a frame.
pub struct GpuTimer {
    queries: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    readback: Vec<wgpu::Buffer>,
    slots: Vec<Slot>,
    nanoseconds_per_tick: f64,
    frames: u64,
    newest: Option<(u64, u64)>,
}

impl GpuTimer {
    /// `None` when the device was made without `TIMER_FEATURES`.
    pub fn new(device: &Device, queue: &Queue) -> Option<Self> {
        if !device.features().contains(TIMER_FEATURES) {
            return None;
        }
        let queries = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("zelazo frame timer"),
            ty: wgpu::QueryType::Timestamp,
            count: 2 * SLOTS,
        });
        let resolved = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("zelazo frame timer resolve"),
            size: u64::from(SLOTS) * wgpu::QUERY_RESOLVE_BUFFER_ALIGNMENT,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback = (0..SLOTS)
            .map(|_| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("zelazo frame timer readback"),
                    size: PAIR_BYTES,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                })
            })
            .collect();
        Some(Self {
            queries,
            resolved,
            readback,
            slots: (0..SLOTS).map(|_| Slot::Free).collect(),
            nanoseconds_per_tick: f64::from(queue.get_timestamp_period()),
            frames: 0,
            newest: None,
        })
    }

    /// Writes the first timestamp of a frame; `None` while every slot waits for the GPU.
    pub fn begin(&mut self, encoder: &mut CommandEncoder) -> Option<Timing> {
        for slot in &mut self.slots {
            if matches!(slot, Slot::Encoding) {
                *slot = Slot::Free;
            }
        }
        let (index, slot) = (0..SLOTS)
            .zip(&mut self.slots)
            .find(|(_, slot)| matches!(slot, Slot::Free))?;
        *slot = Slot::Encoding;
        encoder.write_timestamp(&self.queries, 2 * index);
        Some(Timing(index))
    }

    pub fn end(&self, encoder: &mut CommandEncoder, Timing(index): Timing) -> Timed {
        encoder.write_timestamp(&self.queries, 2 * index + 1);
        let offset = u64::from(index) * wgpu::QUERY_RESOLVE_BUFFER_ALIGNMENT;
        encoder.resolve_query_set(&self.queries, 2 * index..2 * index + 2, &self.resolved, offset);
        if let Some(readback) = self.readback.get(index as usize) {
            encoder.copy_buffer_to_buffer(&self.resolved, offset, readback, 0, PAIR_BYTES);
        }
        Timed(index)
    }

    pub fn submitted(&mut self, Timed(index): Timed) {
        let (Some(readback), Some(slot)) = (self.readback.get(index as usize), self.slots.get_mut(index as usize))
        else {
            return;
        };
        let (sender, mapped) = channel();
        readback.slice(..).map_async(wgpu::MapMode::Read, move |result| {
            // A dropped timer no longer waits for the result.
            drop(sender.send(result));
        });
        self.frames += 1;
        *slot = Slot::Mapping {
            frame: self.frames,
            mapped,
        };
    }

    /// Microseconds the GPU spent on the newest frame whose timestamps came back so far, without waiting.
    pub fn latest_us(&mut self, device: &Device) -> Option<u64> {
        // Only drives the map callbacks; a lost device shows itself on the next submit.
        drop(device.poll(wgpu::PollType::Poll));
        for (slot, buffer) in self.slots.iter_mut().zip(&self.readback) {
            let Slot::Mapping { frame, mapped } = slot else {
                continue;
            };
            let frame = *frame;
            let measured = match mapped.try_recv() {
                Err(TryRecvError::Empty) => continue,
                Ok(Ok(())) => read_pair(buffer),
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => None,
            };
            *slot = Slot::Free;
            if let Some(ticks) = measured
                && self.newest.is_none_or(|(newest, _)| newest < frame)
            {
                let micros = ticks as f64 * self.nanoseconds_per_tick / 1000.0;
                self.newest = Some((frame, micros.round() as u64));
            }
        }
        self.newest.map(|(_, micros)| micros)
    }
}

fn read_pair(buffer: &wgpu::Buffer) -> Option<u64> {
    let ticks = buffer.slice(..).get_mapped_range().ok().and_then(|mapped| {
        let stamp = |at: usize| {
            mapped
                .get(at..at + 8)
                .and_then(|bytes| bytes.try_into().ok())
                .map(u64::from_le_bytes)
        };
        stamp(8)?.checked_sub(stamp(0)?)
    });
    buffer.unmap();
    ticks
}
