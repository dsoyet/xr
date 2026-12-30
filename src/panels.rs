use crate::{Frame, Quad, runtime::Chain};
use anyhow::{Result, ensure};
use openxr as xr;

/// Keep the retained images independent of this frame's composition order.
pub(crate) struct Panels {
    pub slots: Vec<Option<Chain<1>>>,
    pub submitted: Vec<(usize, Quad, f32)>,
    // A projected mesh uses the regular eye targets unless a native video
    // renderer already owns those images. Never mix HAL and wgpu recording.
    pub overlay: Option<Chain<2>>,
    pub mesh_at: Option<usize>,
    pub projection_front: bool,
    pub foreground: Option<usize>,
    pub encoder: Option<wgpu::CommandEncoder>,
    pub session: xr::Session<xr::Vulkan>,
}

impl Panels {
    pub fn release(&mut self) -> Result<()> {
        for panel in self.slots.iter_mut().flatten() {
            panel.release()?;
        }
        if let Some(chain) = &mut self.overlay {
            if chain.acquired() {
                chain.release()?;
            } else {
                self.overlay = None;
            }
        }
        Ok(())
    }

    pub fn layers<'a>(&'a self, space: &'a xr::Space) -> Vec<Layer<'a>> {
        self.submitted
            .iter()
            .map(|(slot, quad, angle)| {
                let image = self.slots[*slot].as_ref().unwrap().image(0);
                if *angle == 0. {
                    Layer::Quad(
                        xr::CompositionLayerQuad::new()
                            .layer_flags(if self.foreground == Some(*slot) {
                                xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA
                            } else {
                                xr::CompositionLayerFlags::EMPTY
                            })
                            .space(space)
                            .eye_visibility(xr::EyeVisibility::BOTH)
                            .sub_image(image)
                            .pose(quad.pose)
                            .size(quad.size),
                    )
                } else {
                    Layer::Cylinder(
                        xr::CompositionLayerCylinderKHR::new()
                            .space(space)
                            .eye_visibility(xr::EyeVisibility::BOTH)
                            .sub_image(image)
                            .pose(quad.pose)
                            .radius(quad.size.width / angle)
                            .central_angle(*angle)
                            .aspect_ratio(quad.size.width / quad.size.height),
                    )
                }
            })
            .collect()
    }
}

pub(crate) enum Layer<'a> {
    Quad(xr::CompositionLayerQuad<'a, xr::Vulkan>),
    Cylinder(xr::CompositionLayerCylinderKHR<'a, xr::Vulkan>),
}

impl<'a> Layer<'a> {
    pub fn base(&self) -> &xr::CompositionLayerBase<'a, xr::Vulkan> {
        match self {
            Self::Quad(layer) => layer,
            Self::Cylinder(layer) => layer,
        }
    }
}

impl Frame<'_> {
    /// Composite an acquired application projection above the spatial
    /// panels this frame. Clear outside the video surface to transparent
    /// black. Rendering order and the native encoder stay unchanged.
    pub fn set_projection_front(&mut self, enabled: bool) {
        self.panels.projection_front = enabled;
    }

    /// Whether an application projection was acquired before the panel pass.
    pub fn has_projection(&self) -> bool {
        self.eyes.acquired()
            && (self.panels.mesh_at.is_none()
                || self.panels.overlay.as_ref().is_some_and(Chain::acquired))
    }

    /// Submit a retained mono layer, back to front. A zero angle means a
    /// flat quad. For a cylinder, use its axis pose (the arc midpoint plus
    /// radius along local +Z), arc length in metres and angle in radians.
    pub fn panel(
        &mut self,
        slot: usize,
        quad: Quad,
        angle: f32,
        dirty: bool,
        draw: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::TextureView),
    ) -> Result<()> {
        ensure!(slot < self.gpu.panel_limit, "Invalid panel slot {slot}");
        ensure!(
            !self.panels.submitted.iter().any(|p| p.0 == slot),
            "Panel already submitted"
        );
        ensure!(
            !quad.over_projection || self.has_projection(),
            "Projection not acquired"
        );
        ensure!(
            quad.size.width.is_finite()
                && quad.size.height.is_finite()
                && quad.size.width > 0.
                && quad.size.height > 0.,
            "Invalid panel size"
        );
        ensure!(
            angle == 0.
                || (self.gpu.cylinder
                    && angle > 0.
                    && angle <= std::f32::consts::TAU
                    && (quad.size.width / angle).is_finite()),
            "Invalid or unavailable cylinder"
        );
        let target = self.gpu.quad.unwrap();
        let screen = &mut self.panels.slots[slot];
        if screen.is_none() {
            let chain = Chain::new(self.gpu.device, &self.panels.session, target.extent)?;
            ensure!(chain.format == target.format, "Panel format mismatch");
            *screen = Some(chain);
            log::info!("Panel allocated slot={slot}");
        }
        let screen = screen.as_mut().unwrap();
        if dirty || screen.updates == 0 {
            screen.acquire()?;
            let encoder = self
                .panels
                .encoder
                .get_or_insert_with(|| self.gpu.device.create_command_encoder(&Default::default()));
            draw(encoder, &screen.views()[0]);
        }
        self.panels.submitted.push((slot, quad, angle));
        Ok(())
    }

    /// Submit one transparent, premultiplied quad above a video projection.
    /// Call last, using a retained slot distinct from the content panels.
    pub fn foreground(
        &mut self,
        slot: usize,
        quad: Quad,
        dirty: bool,
        draw: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::TextureView),
    ) -> Result<()> {
        ensure!(
            self.panels.foreground.is_none() && quad.over_projection,
            "Invalid foreground"
        );
        // A projection consumes one of the available composition layers.
        ensure!(
            self.panels.submitted.len() + usize::from(self.panels.mesh_at.is_some()) + 2
                <= self.gpu.panel_limit,
            "No foreground layer available"
        );
        self.panel(slot, quad, 0., dirty, draw)?;
        self.panels.foreground = Some(slot);
        Ok(())
    }

    /// Drop an unused slot. A later submission allocates and repaints it.
    pub fn release_panel(&mut self, slot: usize) {
        if !self.panels.submitted.iter().any(|p| p.0 == slot)
            && let Some(screen) = self.panels.slots.get_mut(slot)
            && screen.take().is_some()
        {
            log::info!("Panel released slot={slot}");
        }
    }

    /// Project one curved Canvas when native cylinders are unavailable.
    /// Submit fallback meshes together in back-to-front order, after any
    /// native eye renderer. They share one transparent projection layer.
    pub fn mesh(&mut self, draw: impl Fn(usize, &mut wgpu::RenderPass<'_>)) -> Result<()> {
        let first = self.panels.mesh_at.is_none();
        if first {
            if self.eyes.acquired() {
                if self.panels.overlay.is_none() {
                    self.panels.overlay = Some(Chain::new(
                        self.gpu.device,
                        &self.panels.session,
                        self.gpu.extent,
                    )?);
                }
                self.panels.overlay.as_mut().unwrap().acquire()?;
            } else {
                self.eyes.acquire()?;
            }
            self.panels.mesh_at = Some(self.panels.submitted.len());
        }
        let chain = self
            .panels
            .overlay
            .as_ref()
            .filter(|c| c.acquired())
            .unwrap_or(self.eyes);
        let encoder = self
            .panels
            .encoder
            .get_or_insert_with(|| self.gpu.device.create_command_encoder(&Default::default()));
        for (i, view) in chain.views().iter().enumerate() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: if first {
                            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                        } else {
                            wgpu::LoadOp::Load
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            draw(i, &mut pass);
        }
        Ok(())
    }
}
