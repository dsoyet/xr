//! Standalone Android OpenXR rendering on the runtime-selected Vulkan device.
mod gpu;
mod input;
mod runtime;

pub use android_activity::AndroidApp;
pub use input::Controller;
pub use openxr;
pub use runtime::run;
pub use wgpu;

/// The submission queue is shared with OpenXR. Leave submission to the runtime.
pub struct Gpu<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub format: wgpu::TextureFormat,
    /// Width and height of one eye in pixels.
    pub extent: [u32; 2],
}

pub trait Application: Sized {
    /// Opt into an OpenXR Touch controller action before the session begins.
    const RIGHT_TRIGGER: bool = false;

    /// Opt into the full right Touch sample, including the trigger.
    const RIGHT_CONTROLLER: bool = false;

    /// Opt into Android hardware buffer import when supported by the XR device.
    const ANDROID_VIDEO: bool = false;

    fn new(gpu: &Gpu<'_>) -> Self;
    /// Record both eyes. The runtime submits the commands when this returns.
    fn render(&mut self, frame: Frame<'_>);
}

pub struct Frame<'a> {
    pub gpu: &'a Gpu<'a>,
    pub predicted_display_time: openxr::Time,
    /// Left and right poses in LOCAL space and their respective asymmetric FOVs.
    pub views: [openxr::View; 2],
    /// Analog value in 0..=1, absent when disabled or inactive.
    pub right_trigger: Option<f32>,
    pub controller: Option<Controller>,
    targets: &'a [wgpu::TextureView; 2],
    encoder: &'a mut wgpu::CommandEncoder,
}

impl Frame<'_> {
    /// Record native rendering into both acquired views, e.g. an external
    /// Android YCbCr texture that requires a Vulkan immutable sampler.
    ///
    /// # Safety
    /// Use the supplied encoder exclusively for raw Vulkan commands. Never
    /// retain views beyond this callback, finish or submit the encoder, or
    /// destroy runtime-owned resources. Leave both layers in color attachment
    /// layout and retain referenced resources until the submission completes.
    pub unsafe fn with_eye_targets<T>(
        &mut self,
        f: impl FnOnce(&mut wgpu::CommandEncoder, &[wgpu::TextureView; 2]) -> T,
    ) -> T {
        f(self.encoder, self.targets)
    }

    /// Clear and draw to eye 0 (left) or 1 (right). Only the pass escapes,
    /// so applications cannot keep a swapchain view after image release.
    pub fn begin_eye(&mut self, eye: usize, clear: wgpu::Color) -> wgpu::RenderPass<'_> {
        self.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.targets[eye],
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        })
    }
}
