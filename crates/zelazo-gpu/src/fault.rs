//! Errors a wgpu device tells outside of any call: wgpu's own handler panics on them, a window draws on with another
//! device or renderer instead.

use std::sync::{Arc, Mutex, PoisonError};

use crate::error::GpuError;

/// The first error of a device nobody has asked about yet; later ones mostly follow from it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Fault(Arc<Mutex<Option<GpuError>>>);

impl Fault {
    /// Hears of everything `device` reports from now on.
    pub fn watch(&self, device: &wgpu::Device) {
        let lost = self.clone();
        device.set_device_lost_callback(move |reason, message| {
            let told = if message.is_empty() {
                format!("{reason:?}")
            } else {
                message
            };
            lost.set(GpuError::DeviceLost(told));
        });
        let failed = self.clone();
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            failed.set(GpuError::Device(error.to_string()));
        }));
    }

    fn set(&self, error: GpuError) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert(error);
    }

    pub fn take(&self) -> Option<GpuError> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::Fault;
    use crate::{Gpu, error::GpuError};

    #[test]
    fn an_error_and_the_loss_of_a_watched_device_are_told_instead_of_a_panic() {
        if std::env::var_os("ZELAZO_NO_GPU").is_some() {
            return;
        }
        let gpu = Gpu::headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
        let fault = Fault::default();
        fault.watch(&gpu.device);
        assert!(fault.take().is_none());
        let refused = wgpu::BufferDescriptor {
            label: None,
            size: 4,
            usage: wgpu::BufferUsages::empty(),
            mapped_at_creation: false,
        };
        drop(gpu.device.create_buffer(&refused));
        assert!(matches!(fault.take(), Some(GpuError::Device(_))));
        assert!(fault.take().is_none(), "told once");
        gpu.device.destroy();
        drop(gpu.device.poll(wgpu::PollType::Poll));
        assert!(matches!(fault.take(), Some(GpuError::DeviceLost(_))));
    }
}
