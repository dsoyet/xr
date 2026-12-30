use glam::{Mat4, Quat, Vec3};
use xr_runtime::{Application, Frame, Gpu, openxr as xr, wgpu::*};

pub struct Triangle {
    #[cfg(feature = "xr-operator")]
    green: bool,
    #[cfg(feature = "xr-operator")]
    trigger_down: bool,
    pipeline: RenderPipeline,
    eyes: [(Buffer, BindGroup); 2],
    anchor: Option<Mat4>,
}

fn position(view: &xr::View) -> Vec3 {
    let p = view.pose.position;
    Vec3::new(p.x, p.y, p.z)
}

fn rotation(view: &xr::View) -> Quat {
    let q = view.pose.orientation;
    Quat::from_xyzw(q.x, q.y, q.z, q.w)
}

impl Application for Triangle {
    const RIGHT_CONTROLLER: bool = cfg!(feature = "xr-operator");

    fn new(gpu: &Gpu) -> Self {
        let dev = gpu.device;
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
                targets: &[Some(gpu.format.into())],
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
            #[cfg(feature = "xr-operator")]
            trigger_down: false,
            pipeline,
            eyes,
            anchor: None,
        }
    }

    fn render(&mut self, mut frame: Frame) {
        #[cfg(feature = "xr-operator")]
        {
            let down = frame.right_trigger.unwrap_or_default() > 0.5;
            if down && !self.trigger_down {
                self.green = !self.green;
                log::info!("Touch {:?}", frame.controller);
                log::info!("Right trigger pressed, green={}", self.green);
            }
            self.trigger_down = down;
        }
        let views = frame.views;
        // Freeze the initial binocular midpoint and direction in LOCAL space.
        let model = *self.anchor.get_or_insert_with(|| {
            Mat4::from_rotation_translation(
                rotation(&views[0]).slerp(rotation(&views[1]), 0.5),
                (position(&views[0]) + position(&views[1])) * 0.5,
            )
        });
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
            frame.gpu.queue.write_buffer(
                buffer,
                0,
                matrix.to_cols_array().map(f32::to_ne_bytes).as_flattened(),
            );
            let mut pass = frame.begin_eye(i, Color::BLACK);
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, group, &[]);
            #[cfg(feature = "xr-operator")]
            let first = u32::from(self.green);
            #[cfg(not(feature = "xr-operator"))]
            let first = 0;
            pass.draw(0..3, first..first + 1);
        }
    }
}
