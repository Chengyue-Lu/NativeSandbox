use std::{
    io,
    sync::mpsc::{self, Receiver, Sender},
};

use crate::profile::FrameStamp;

const SLOTS: usize = 8;
const QUERY_BYTES: u64 = 2 * wgpu::QUERY_SIZE as u64;

pub struct GpuProfile {
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    readback: [wgpu::Buffer; SLOTS],
    free: Vec<usize>,
    send: Sender<(usize, FrameStamp, bool)>,
    receive: Receiver<(usize, FrameStamp, bool)>,
    period_ns: f64,
}

impl GpuProfile {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let queries = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("frame timestamps"),
            ty: wgpu::QueryType::Timestamp,
            count: 2,
        });
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("frame timestamp storage"),
                size: QUERY_BYTES,
                usage,
                mapped_at_creation: false,
            })
        };
        let (send, receive) = mpsc::channel();
        Self {
            queries,
            resolve: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            readback: std::array::from_fn(|_| {
                buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ)
            }),
            free: (0..SLOTS).collect(),
            send,
            receive,
            period_ns: f64::from(queue.get_timestamp_period()),
        }
    }

    pub fn reserve(&mut self) -> Option<usize> {
        self.free.pop()
    }

    pub fn timestamps(&self, begin: bool, end: bool) -> wgpu::RenderPassTimestampWrites<'_> {
        wgpu::RenderPassTimestampWrites {
            query_set: &self.queries,
            beginning_of_pass_write_index: begin.then_some(0),
            end_of_pass_write_index: end.then_some(1),
        }
    }

    pub fn resolve(&self, encoder: &mut wgpu::CommandEncoder, slot: usize, stamp: FrameStamp) {
        // Queue submission orders reuse of the query set and resolve buffer. Only a
        // readback buffer has to remain reserved until its CPU mapping is released.
        let readback = &self.readback[slot];
        encoder.resolve_query_set(&self.queries, 0..2, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, readback, 0, QUERY_BYTES);
        let send = self.send.clone();
        encoder.map_buffer_on_submit(readback, wgpu::MapMode::Read, .., move |result| {
            let _ = send.send((slot, stamp, result.is_ok()));
        });
    }

    pub fn collect(
        &mut self,
        device: &wgpu::Device,
        mut record: impl FnMut(FrameStamp, f64) -> io::Result<()>,
    ) -> io::Result<()> {
        let _ = device.poll(wgpu::PollType::Poll);
        while let Ok((slot, stamp, mapped)) = self.receive.try_recv() {
            let buffer = &self.readback[slot];
            let ticks = mapped.then(|| {
                let bytes = buffer.get_mapped_range(..);
                let [start, end] = bytemuck::pod_read_unaligned::<[u64; 2]>(&bytes);
                end.checked_sub(start).filter(|_| start != 0)
            });
            if mapped {
                buffer.unmap();
            }
            self.free.push(slot);
            if let Some(Some(ticks)) = ticks {
                record(stamp, ticks as f64 * self.period_ns / 1_000.0)?;
            }
        }
        Ok(())
    }
}
