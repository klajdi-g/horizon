//! The open screen shown on a plane in the world (a native mod's `screen_plane`): the screen's
//! slice of the HUD batch is drawn into a picture of its own at the window's size, then that
//! picture is drawn as a textured rectangle, or a cylinder's arc, with the world's camera.
//!
//! The picture keeps the HUD's blending over a transparent start, so it holds premultiplied
//! colour, and the plane blends it over the frame as such.

use glam::{DVec3, Mat4, Vec3};
use std::ops::Range;

use super::hud_coverage::{self, Pipeline};
use crate::hud::{HudBatch, HudRenderer};

/// Segments of a curved plane's arc.
const ARC_SEGMENTS: usize = 32;
/// Below this arc (radians) a plane is flat.
const FLAT_ARC: f32 = 1e-4;

/// Where and how the frame shows the open screen in the world, carried by the HUD batch.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenPlaneDraw {
    /// The open screen's vertices in the batch, drawn into the plane's picture this frame;
    /// `None` shows the picture last drawn (a screen that already closed).
    pub capture: Option<Range<u32>>,
    /// The plane's centre in the world.
    pub center: DVec3,
    /// From the centre to the middle of the right edge, and to the middle of the top edge.
    pub right: Vec3,
    pub up: Vec3,
    /// The arc it bends into about its vertical axis, in radians; 0 is flat.
    pub arc: f32,
    /// Straight-alpha RGBA multiplying the picture.
    pub color: [f32; 4],
    /// The drop shadow's world offset and opacity (0 draws none).
    pub shadow_offset: Vec3,
    pub shadow_alpha: f32,
    /// Linear filtering, else nearest.
    pub linear: bool,
}

impl ScreenPlaneDraw {
    /// Whether every value is finite and the plane has an area.
    pub fn is_valid(&self) -> bool {
        self.center.is_finite()
            && self.right.is_finite()
            && self.up.is_finite()
            && self.arc.is_finite()
            && self.shadow_offset.is_finite()
            && self.shadow_alpha.is_finite()
            && self.color.iter().all(|c| c.is_finite())
            && self.right.length_squared() > 0.0
            && self.up.length_squared() > 0.0
    }

    fn curved(&self) -> bool {
        self.arc.abs() > FLAT_ARC
    }

    /// The plane's facing: `right × up`, normalized.
    fn normal(&self) -> Vec3 {
        self.right.cross(self.up).normalize_or_zero()
    }

    /// Where the ray from `origin` along `dir` meets the plane, as the picture's `[u, v]`
    /// (0 to 1 from the top left), clamped to its edges; `None` when it misses the plane's
    /// surface (parallel, or only behind `origin`).
    pub fn pick(&self, origin: DVec3, dir: DVec3) -> Option<[f32; 2]> {
        let dir = dir.normalize_or_zero();
        if dir == DVec3::ZERO {
            return None;
        }
        let center = self.center;
        let right = self.right.as_dvec3();
        let up = self.up.as_dvec3();
        let (x, y) = if self.curved() {
            let rhat = right.normalize();
            let uhat = up.normalize();
            let n = right.cross(up).normalize();
            let arc = f64::from(self.arc);
            let radius = 2.0 * right.length() / arc;
            let axis = center + n * radius;
            let flat = |v: DVec3| v - uhat * v.dot(uhat);
            let (o, d) = (flat(origin - axis), flat(dir));
            let a = d.dot(d);
            let b = 2.0 * o.dot(d);
            let c = o.dot(o) - radius * radius;
            let disc = b * b - 4.0 * a * c;
            if a < 1e-12 || disc < 0.0 {
                return None;
            }
            let sq = disc.sqrt();
            let roots = [(-b - sq) / (2.0 * a), (-b + sq) / (2.0 * a)];
            let angle = |t: f64| {
                let q = origin + dir * t - axis;
                let r = flat(q);
                let theta = (r.dot(rhat) / radius).atan2(-r.dot(n) / radius);
                (theta, q.dot(uhat))
            };
            let ahead: Vec<_> = roots.into_iter().filter(|t| *t > 0.0).collect();
            let hit = ahead
                .iter()
                .map(|t| angle(*t))
                .find(|(theta, _)| theta.abs() <= arc.abs() / 2.0 + 1e-6)
                .or_else(|| ahead.first().map(|t| angle(*t)))?;
            // θ runs from -arc/2 at the left edge to arc/2 at the right.
            (2.0 * hit.0 / arc, hit.1 / up.length())
        } else {
            let n = right.cross(up);
            let denom = dir.dot(n);
            if denom.abs() < 1e-9 {
                return None;
            }
            let t = (center - origin).dot(n) / denom;
            if t <= 0.0 {
                return None;
            }
            let h = origin + dir * t - center;
            (
                h.dot(right) / right.length_squared(),
                h.dot(up) / up.length_squared(),
            )
        };
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let u = ((x + 1.0) / 2.0).clamp(0.0, 1.0) as f32;
        let v = ((1.0 - y) / 2.0).clamp(0.0, 1.0) as f32;
        Some([u, v])
    }

    /// The plane's triangles around `camera` (camera-relative), shifted by `offset`, each
    /// vertex tinted `rgba` (premultiplied).
    fn triangles(&self, camera: DVec3, offset: Vec3, rgba: [f32; 4], out: &mut Vec<Vertex>) {
        let base = (self.center - camera).as_vec3() + offset;
        let up = self.up;
        let column = |i: usize| -> (Vec3, f32) {
            let s = i as f32 / ARC_SEGMENTS as f32;
            if !self.curved() {
                return (self.right * (2.0 * s - 1.0), s);
            }
            let n = self.normal();
            let rhat = self.right.normalize_or_zero();
            let radius = 2.0 * self.right.length() / self.arc;
            let theta = -self.arc / 2.0 + self.arc * s;
            (
                rhat * (radius * theta.sin()) + n * (radius * (1.0 - theta.cos())),
                s,
            )
        };
        let columns = if self.curved() { ARC_SEGMENTS } else { 1 };
        let step = ARC_SEGMENTS / columns;
        for i in 0..columns {
            let (x0, u0) = column(i * step);
            let (x1, u1) = column((i + 1) * step);
            let corner = |x: Vec3, u: f32, top: bool| Vertex {
                position: (base + x + if top { up } else { -up }).to_array(),
                uv: [u, if top { 0.0 } else { 1.0 }],
                color: rgba,
            };
            let quad = [
                corner(x0, u0, true),
                corner(x0, u0, false),
                corner(x1, u1, false),
                corner(x1, u1, true),
            ];
            out.extend([0, 1, 2, 0, 2, 3].map(|k| quad[k]));
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    position: [f32; 3],
    uv: [f32; 2],
    color: [f32; 4],
}

const SHADER: &str = r"
struct Globals { view_proj: mat4x4<f32> };
@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var picture_sampler: sampler;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(@location(0) position: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) color: vec4<f32>) -> VsOut {
    var out: VsOut;
    out.clip = globals.view_proj * vec4<f32>(position, 1.0);
    out.uv = uv;
    out.color = color;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return textureSample(picture, picture_sampler, in.uv) * in.color;
}
";

/// The screen's own picture, at the window's size.
struct Picture {
    size: [u32; 2],
    view: wgpu::TextureView,
    linear: wgpu::BindGroup,
    nearest: wgpu::BindGroup,
}

/// Draws the open screen on a plane in the world.
pub(crate) struct ScreenPlaneRenderer {
    pipeline: Pipeline,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    vertices: wgpu::Buffer,
    capacity: u64,
    linear: wgpu::Sampler,
    nearest: wgpu::Sampler,
    format: wgpu::TextureFormat,
    picture: Option<Picture>,
    /// The picture holds a screen (one was captured since it was made).
    captured: bool,
    scratch: Vec<Vertex>,
}

impl ScreenPlaneRenderer {
    /// For a frame whose HUD draws in `format`, with HDR coverage when `coverage`.
    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat, coverage: bool) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Screen plane bindings"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Screen plane layout"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Screen plane"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x4];
        let desc = wgpu::RenderPipelineDescriptor {
            label: Some("Screen plane"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        };
        let pipeline = Pipeline::new(
            device,
            &desc,
            wgpu::ShaderSource::Wgsl(SHADER.into()),
            coverage,
        )
        .expect("the screen plane's coverage");
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Screen plane camera"),
            size: std::mem::size_of::<Mat4>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let capacity = 1024;
        let vertices = Self::vertex_buffer(device, capacity);
        let sampler = |label, filter| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                mag_filter: filter,
                min_filter: filter,
                ..Default::default()
            })
        };
        Self {
            pipeline,
            layout,
            uniform,
            vertices,
            capacity,
            linear: sampler("Screen plane linear", wgpu::FilterMode::Linear),
            nearest: sampler("Screen plane nearest", wgpu::FilterMode::Nearest),
            format,
            picture: None,
            captured: false,
            scratch: Vec::new(),
        }
    }

    fn vertex_buffer(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Screen plane vertices"),
            size: capacity * std::mem::size_of::<Vertex>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// The picture at `size`, made again (and emptied) when the window's size changed.
    fn picture(&mut self, device: &wgpu::Device, size: [u32; 2]) -> &Picture {
        if self.picture.as_ref().is_none_or(|p| p.size != size) {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Screen plane picture"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            let group = |sampler: &wgpu::Sampler| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Screen plane"),
                    layout: &self.layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: self.uniform.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Sampler(sampler),
                        },
                    ],
                })
            };
            let (linear, nearest) = (group(&self.linear), group(&self.nearest));
            self.picture = Some(Picture {
                size,
                view,
                linear,
                nearest,
            });
            self.captured = false;
        }
        self.picture.as_ref().expect("made above")
    }

    /// Draws the batch's `range` (the open screen, prepared with the rest of the HUD) into the
    /// picture, over transparency.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn capture(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        hud: &HudRenderer,
        depth: &wgpu::TextureView,
        batch: &HudBatch,
        size: [u32; 2],
        range: Range<u32>,
    ) {
        if size.contains(&0) {
            return;
        }
        let view = &self.picture(device, size).view;
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Screen plane clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        hud.draw_range(encoder, view, None, depth, batch, size, range, None);
        self.captured = true;
    }

    /// Draws the picture on `plane` into `target` (with HDR `coverage`), seen through the
    /// camera-relative `view_proj` from `camera`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        coverage: Option<&wgpu::TextureView>,
        plane: &ScreenPlaneDraw,
        view_proj: Mat4,
        camera: DVec3,
    ) {
        if !self.captured || self.picture.is_none() {
            return;
        }
        let [r, g, b, a] = plane.color.map(|c| c.clamp(0.0, 1.0));
        let mut vertices = std::mem::take(&mut self.scratch);
        vertices.clear();
        let shadow = plane.shadow_alpha.clamp(0.0, 1.0) * a;
        if shadow > 0.0 {
            plane.triangles(
                camera,
                plane.shadow_offset,
                [0.0, 0.0, 0.0, shadow],
                &mut vertices,
            );
        }
        plane.triangles(camera, Vec3::ZERO, [r * a, g * a, b * a, a], &mut vertices);
        let count = vertices.len() as u64;
        if count > self.capacity {
            self.capacity = count.next_power_of_two();
            self.vertices = Self::vertex_buffer(device, self.capacity);
        }
        queue.write_buffer(&self.vertices, 0, bytemuck::cast_slice(&vertices));
        queue.write_buffer(
            &self.uniform,
            0,
            bytemuck::cast_slice(&view_proj.to_cols_array()),
        );
        self.scratch = vertices;
        let picture = self.picture.as_ref().expect("checked above");
        let mut attachments = vec![Some(wgpu::RenderPassColorAttachment {
            view: target,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })];
        if let Some(view) = coverage {
            attachments.push(Some(hud_coverage::attachment(view)));
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Screen plane"),
            color_attachments: &attachments,
            ..Default::default()
        });
        pass.set_pipeline(self.pipeline.get(coverage.is_some()));
        pass.set_bind_group(
            0,
            if plane.linear {
                &picture.linear
            } else {
                &picture.nearest
            },
            &[],
        );
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.draw(0..count as u32, 0..1);
    }

    /// Frees the picture once no plane is shown.
    pub(crate) fn release(&mut self) {
        self.picture = None;
        self.captured = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 4 by 2 plane 3 blocks ahead of the origin along -Z, facing it.
    fn plane(arc: f32) -> ScreenPlaneDraw {
        ScreenPlaneDraw {
            capture: None,
            center: DVec3::new(0.0, 0.0, -3.0),
            right: Vec3::new(2.0, 0.0, 0.0),
            up: Vec3::new(0.0, 1.0, 0.0),
            arc,
            color: [1.0; 4],
            shadow_offset: Vec3::ZERO,
            shadow_alpha: 0.0,
            linear: true,
        }
    }

    fn close(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4
    }

    #[test]
    fn flat_plane_maps_rays_to_the_picture() {
        let p = plane(0.0);
        let o = DVec3::ZERO;
        assert!(close(
            p.pick(o, DVec3::new(0.0, 0.0, -1.0)).unwrap(),
            [0.5, 0.5]
        ));
        // The top-left corner, (-2, 1, -3).
        assert!(close(
            p.pick(o, DVec3::new(-2.0, 1.0, -3.0)).unwrap(),
            [0.0, 0.0]
        ));
        // A quarter in from the right, a quarter up from the bottom: (1, -0.5, -3).
        assert!(close(
            p.pick(o, DVec3::new(1.0, -0.5, -3.0)).unwrap(),
            [0.75, 0.75]
        ));
        // Beyond the edge it sticks to the edge; behind the camera it misses.
        assert!(close(
            p.pick(o, DVec3::new(9.0, 0.0, -3.0)).unwrap(),
            [1.0, 0.5]
        ));
        assert_eq!(p.pick(o, DVec3::new(0.0, 0.0, 1.0)), None);
    }

    #[test]
    fn curved_plane_keeps_its_centre_and_edges() {
        // A 90 degree arc bending towards the viewer: its width (4) is the arc's length, so
        // the radius is 8/π and the edges sit at ±r·sin(45°), r·(1-cos(45°)) nearer.
        let p = plane(std::f32::consts::FRAC_PI_2);
        let o = DVec3::ZERO;
        assert!(close(
            p.pick(o, DVec3::new(0.0, 0.0, -1.0)).unwrap(),
            [0.5, 0.5]
        ));
        let r = 8.0 / std::f64::consts::PI;
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let right_edge = DVec3::new(r * s, 0.0, -3.0 + r * (1.0 - s));
        let uv = p.pick(o, right_edge).unwrap();
        assert!(close(uv, [1.0, 0.5]), "{uv:?}");
        // Halfway along the arc to the right (22.5 degrees) is three quarters across.
        let a = std::f64::consts::FRAC_PI_8;
        let mid = DVec3::new(r * a.sin(), 0.0, -3.0 + r * (1.0 - a.cos()));
        let uv = p.pick(o, mid).unwrap();
        assert!(close(uv, [0.75, 0.5]), "{uv:?}");
    }

    #[test]
    fn tessellation_spans_the_picture() {
        let mut flat = Vec::new();
        plane(0.0).triangles(DVec3::ZERO, Vec3::ZERO, [1.0; 4], &mut flat);
        assert_eq!(flat.len(), 6);
        let xs: Vec<f32> = flat.iter().map(|v| v.position[0]).collect();
        assert_eq!(xs.iter().cloned().fold(f32::INFINITY, f32::min), -2.0);
        let mut curved = Vec::new();
        plane(1.0).triangles(DVec3::ZERO, Vec3::ZERO, [1.0; 4], &mut curved);
        assert_eq!(curved.len(), ARC_SEGMENTS * 6);
        assert!(curved.iter().any(|v| v.uv == [1.0, 0.0]));
    }
}
