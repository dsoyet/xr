use glam::{Mat4, Quat, Vec3};
use openxr as xr;
use wgpu::*;

pub struct Triangle {
    #[cfg(feature = "xr-operator")]
    pub green: bool,
    pipeline: RenderPipeline,
    eyes: [(Buffer, BindGroup); 2],
    anchor: Option<Mat4>,
}

pub fn position(view: &xr::View) -> Vec3 {
    let p = view.pose.position;
    Vec3::new(p.x, p.y, p.z)
}

fn rotation(view: &xr::View) -> Quat {
    let q = view.pose.orientation;
    Quat::from_xyzw(q.x, q.y, q.z, q.w)
}

impl Triangle {
    pub fn new(dev: &Device, format: TextureFormat) -> Self {
        let shader = dev.create_shader_module(include_wgsl!("triangle.wgsl"));
        let pipeline = dev.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let eyes = std::array::from_fn(|_| {
            let buffer = dev.create_buffer(&BufferDescriptor {
                label: None,
                size: 64,
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let group = dev.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                }],
            });
            (buffer, group)
        });
        Self {
            #[cfg(feature = "xr-operator")]
            green: false,
            pipeline,
            eyes,
            anchor: None,
        }
    }

    pub fn draw(
        &mut self,
        dev: &Device,
        queue: &Queue,
        targets: &[TextureView; 2],
        views: &[xr::View],
    ) {
        // Freeze the initial binocular midpoint and direction in LOCAL space.
        let model = *self.anchor.get_or_insert_with(|| {
            Mat4::from_rotation_translation(
                rotation(&views[0]).slerp(rotation(&views[1]), 0.5),
                (position(&views[0]) + position(&views[1])) * 0.5,
            )
        });
        let mut encoder = dev.create_command_encoder(&Default::default());
        for (i, view) in views.iter().enumerate() {
            let f = view.fov;
            let n = 0.05;
            let projection = glam::camera::rh::proj::directx::frustum(
                n * f.angle_left.tan(),
                n * f.angle_right.tan(),
                n * f.angle_down.tan(),
                n * f.angle_up.tan(),
                n,
                50.0,
            );
            let eye = Mat4::from_rotation_translation(rotation(view), position(view));
            let matrix = projection * eye.inverse() * model;
            let (buffer, group) = &self.eyes[i];
            queue.write_buffer(
                buffer,
                0,
                matrix.to_cols_array().map(f32::to_ne_bytes).as_flattened(),
            );
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &targets[i],
                    resolve_target: None,
                    depth_slice: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::BLACK),
                        store: StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, group, &[]);
            #[cfg(feature = "xr-operator")]
            let first = u32::from(self.green);
            #[cfg(not(feature = "xr-operator"))]
            let first = 0;
            pass.draw(0..3, first..first + 1);
        }
        queue.submit([encoder.finish()]);
    }
}
