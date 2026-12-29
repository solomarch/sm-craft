//! Pure-Rust Liquid Glass Studio engine:
//! 1. Real-time GPU WGSL Liquid Glass backdrop shader (refractive bokeh spheres + cursor prism lens).
//! 2. 60 FPS Telemetry Waveform Oscilloscope (works on both wgpu and tiny-skia via Mesh::Solid).
//! 3. Spring-physics dock crystal-lens integrator.

use crate::theme;
use iced::advanced::graphics::color;
use iced::advanced::graphics::mesh::{self, Indexed, Mesh, SolidVertex2D};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::Tree;
use iced::advanced::Widget;
use iced::widget::{column, container, shader, text};
use iced::{wgpu, Border, Color, Element, Fill, Length, Point, Rectangle, Size, Transformation};
use std::collections::VecDeque;
use std::time::Instant;

const WGSL_LIQUID_GLASS: &str = r#"
struct Uniforms {
    resolution_time: vec4<f32>,  // width, height, time_secs, cursor_active
    cursor_optics: vec4<f32>,    // cursor_x_uv, cursor_y_uv, ior, thickness_norm
    tuning: vec4<f32>,           // dispersion, corner_tension, glass_opacity, rim_alpha
    polarity: vec4<f32>,         // is_daylight, bg_r, bg_g, bg_b
    accent: vec4<f32>,           // r, g, b, 1.0
    glow: vec4<f32>,             // r, g, b, 1.0
    model_interact: vec4<f32>,   // model_u, model_v, model_strength, model_motion
    profile_interact: vec4<f32>, // card_cx_u, card_cy_u, card_hw_u, card_hh_u
};

@group(0) @binding(0)
var<uniform> u: Uniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    let p = positions[idx];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}

fn sample_ambient(p: vec2<f32>, aspect: f32, t: f32) -> vec3<f32> {
    let daylight = u.polarity.x;
    let base_bg = u.polarity.yzw;
    let acc = u.accent.xyz;
    let glw = u.glow.xyz;
    let disp = u.tuning.x;
    let rim_a = u.tuning.w;
    let thick = u.cursor_optics.w;

    var col = base_bg;

    // Cursor surface ripple + wake
    let cursor_active = u.resolution_time.w;
    var cur_ripple = 0.0;
    var cur_glow = 0.0;
    if (cursor_active > 0.01) {
        let c_dv = vec2<f32>((p.x - u.cursor_optics.x) * aspect, p.y - u.cursor_optics.y);
        let d_cur = length(c_dv);
        cur_ripple = sin(d_cur * 26.0 - t * 4.8) * exp(-d_cur * 4.2) * cursor_active;
        cur_glow = exp(-d_cur * 5.2) * cursor_active;
    }

    // 3D Companion model wake + hydrodynamic lift
    let m_strength = u.model_interact.z;
    var mod_ripple = 0.0;
    var mod_lift = 0.0;
    var mod_wake = 0.0;
    if (m_strength > 0.01) {
        let m_dv = vec2<f32>((p.x - u.model_interact.x) * aspect, p.y - u.model_interact.y);
        let d_mod = length(m_dv);
        let spd = u.model_interact.w;
        mod_ripple = sin(d_mod * 22.0 - t * (3.2 + spd * 2.2)) * exp(-d_mod * 4.6) * m_strength;
        mod_lift = exp(-d_mod * 4.8) * m_strength * (0.036 + 0.028 * spd);
        mod_wake = exp(-d_mod * 4.5) * m_strength * (0.45 + 0.35 * sin(d_mod * 14.0 - t * 3.0 + spd * 2.5));
    }

    // Active Profile Deck card deflection + liquid border halo
    var card_deflect = 0.0;
    var card_rim = 0.0;
    if (u.profile_interact.z > 0.005) {
        let q = abs(p - u.profile_interact.xy) - u.profile_interact.zw;
        let box_d = length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0);
        let sign_y = select(-1.0, 1.0, p.y >= u.profile_interact.y);
        card_deflect = sign_y * exp(-max(box_d, 0.0) * 14.0) * 0.044;
        card_rim = exp(-abs(box_d) * 24.0) * 0.44;
    }

    // Pure OLED Finish (#000000 true black canvas + thin glossy specular white wave ribbons, zero gray haze)
    let obsidian_sheen = vec3<f32>(0.018, 0.018, 0.022);
    let mid_wave = vec3<f32>(0.075, 0.078, 0.085);
    let bright_crest = mix(vec3<f32>(0.55, 0.56, 0.60), glw, 0.55);

    // Three layered interactive liquid silk ribbons gliding smoothly across true #000000 OLED black
    let w1_y = 0.60 + 0.078 * sin(p.x * 3.1 + t * 0.52) + 0.032 * cos(p.x * 6.4 - t * 0.34)
        + cur_ripple * 0.028 + mod_ripple * 0.024 - mod_lift + card_deflect;
    let w2_y = 0.45 + 0.088 * cos(p.x * 2.4 - t * 0.41 + 1.4) + 0.036 * sin(p.x * 5.2 + t * 0.29)
        - cur_ripple * 0.022 + mod_ripple * 0.030 - mod_lift * 0.72 + card_deflect * 0.85;
    let w3_y = 0.74 + 0.064 * sin(p.x * 3.8 + t * 0.68 + 2.7) + 0.026 * cos(p.x * 7.5 - t * 0.44)
        + cur_ripple * 0.018 - mod_ripple * 0.020 + card_deflect * 0.60;

    // Razor-sharp glossy specular ribbon falloff (eliminates wide flat matte gray fills)
    let band_sharp = 36.0 - 6.0 * thick;
    let d1 = abs(p.y - w1_y);
    let d2 = abs(p.y - w2_y);
    let d3 = abs(p.y - w3_y);

    let ridge1 = exp(-d1 * band_sharp);
    let ridge2 = exp(-d2 * (band_sharp * 0.90));
    let ridge3 = exp(-d3 * (band_sharp * 1.15));

    // Whisper-thin dark obsidian glass glint directly beneath each crest (zero smoky gray fog)
    let body1 = exp(-max(p.y - w1_y, 0.0) * 14.0) * step(0.0, p.y - w1_y) * 0.35;
    let body2 = exp(-max(p.y - w2_y, 0.0) * 16.0) * step(0.0, p.y - w2_y) * 0.25;

    let shimmer = 0.62 + 0.38 * sin(p.x * 4.5 + t * 0.9 + (p.y * 2.0 * aspect));
    let wave_energy = (ridge1 * 0.82 + ridge2 * 0.64 + ridge3 * 0.50) * (0.50 + 0.40 * rim_a) * shimmer;
    let interactive_energy = cur_glow * 0.16 + mod_wake * 0.32 + card_rim * (0.28 + 0.24 * rim_a);
    let deep_wash = clamp(body1 + body2, 0.0, 1.0);

    if (daylight > 0.5) {
        let light_silver = mix(vec3<f32>(0.90, 0.90, 0.92), acc, 0.25);
        col = mix(col, light_silver, deep_wash * 0.18 + wave_energy * 0.24 + interactive_energy * 0.18);
    } else {
        col += obsidian_sheen * deep_wash;
        col += mid_wave * (ridge2 * 0.42 + ridge1 * 0.40 + card_rim * 0.32);
        col += mix(bright_crest, glw, 0.22 * (disp / 1.5)) * (wave_energy * 0.65 + interactive_energy * 0.36);
    }

    return col;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let w = max(u.resolution_time.x, 1.0);
    let h = max(u.resolution_time.y, 1.0);
    let aspect = w / h;
    let t = u.resolution_time.z;
    let cursor_active = u.resolution_time.w;
    let c_uv = u.cursor_optics.xy;
    let ior = u.cursor_optics.z;
    let thick = u.cursor_optics.w;
    let disp = u.tuning.x;
    let tension = u.tuning.y;
    let daylight = u.polarity.x;
    let acc = u.accent.xyz;
    let glw = u.glow.xyz;

    var col = sample_ambient(in.uv, aspect, t);

    if (cursor_active > 0.01) {
        let dvec = vec2<f32>((in.uv.x - c_uv.x) * aspect, in.uv.y - c_uv.y);
        // Blend Euclidean circle with superellipse contour via corner_tension
        let lens_r = 0.14 + 0.10 * thick;
        let p_exp = mix(2.0, 3.2, tension);
        let ax = max(abs(dvec.x) / lens_r, 0.0001);
        let ay = max(abs(dvec.y) / lens_r, 0.0001);
        let s_dist = pow(pow(ax, p_exp) + pow(ay, p_exp), 1.0 / p_exp);

        if (s_dist < 1.35) {
            // Refractive lens distortion inside lens boundary
            let refr_strength = (ior - 1.0) * (0.018 + 0.022 * thick) * cursor_active;
            let lens_mask = 1.0 - smoothstep(0.62, 1.02, s_dist);
            let dlen = length(dvec);
            let dir = select(vec2<f32>(0.0, 0.0), dvec / max(dlen, 0.0001), dlen > 0.0001);
            let offset = dir * refr_strength * lens_mask * s_dist;
            let chrom = dir * (disp * 0.010 * lens_mask * s_dist);

            let r_s = sample_ambient(in.uv - offset - chrom, aspect, t).x;
            let g_s = sample_ambient(in.uv - offset, aspect, t).y;
            let b_s = sample_ambient(in.uv - offset + chrom, aspect, t).z;
            let refr_col = vec3<f32>(r_s, g_s, b_s);
            col = mix(col, refr_col, lens_mask * 0.85);

            // Subtle soft silk-light glow inside the liquid lens (no hard circular ring border)
            let aura = exp(-s_dist * s_dist * 2.4) * 0.14 * cursor_active;
            if (daylight > 0.5) {
                col = mix(col, mix(acc, vec3<f32>(1.0, 1.0, 1.0), 0.65), aura * 0.38);
            } else {
                col += acc * (aura * 0.55);
            }
        }
    }

    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;

#[derive(Debug, Clone)]
pub struct LiquidBackdrop {
    pub time_secs: f32,
    pub cursor_pos: Option<Point>,
    pub active: bool,
    pub model_interact: [f32; 4],
    pub profile_interact: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct LiquidPrimitive {
    uniforms: [f32; 32],
}

impl LiquidPrimitive {
    fn encode_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.uniforms.len() * 4);
        for v in &self.uniforms {
            bytes.extend_from_slice(&v.to_ne_bytes());
        }
        bytes
    }
}

pub struct LiquidPipeline {
    pipeline: wgpu::RenderPipeline,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl shader::Pipeline for LiquidPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("smcraft.liquid_glass.uniforms"),
            size: (32 * std::mem::size_of::<f32>()) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("smcraft.liquid_glass.bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("smcraft.liquid_glass.bg"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("smcraft.liquid_glass.layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("smcraft.liquid_glass.shader"),
            source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(WGSL_LIQUID_GLASS)),
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("smcraft.liquid_glass.pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview: None,
            cache: None,
        });

        Self {
            pipeline,
            uniform_buffer,
            bind_group,
        }
    }
}

impl shader::Primitive for LiquidPrimitive {
    type Pipeline = LiquidPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        _bounds: &Rectangle,
        _viewport: &shader::Viewport,
    ) {
        let bytes = self.encode_bytes();
        queue.write_buffer(&pipeline.uniform_buffer, 0, &bytes);
    }

    fn draw(&self, pipeline: &Self::Pipeline, render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        render_pass.set_pipeline(&pipeline.pipeline);
        render_pass.set_bind_group(0, &pipeline.bind_group, &[]);
        render_pass.draw(0..3, 0..1);
        true
    }
}

impl<Message> shader::Program<Message> for LiquidBackdrop {
    type State = ();
    type Primitive = LiquidPrimitive;

    fn draw(&self, _state: &(), _cursor: iced::mouse::Cursor, bounds: Rectangle) -> Self::Primitive {
        let w = bounds.width.max(1.0);
        let h = bounds.height.max(1.0);
        let (cx, cy, c_active) = match (self.active, self.cursor_pos) {
            (true, Some(p)) => (
                ((p.x - bounds.x) / w).clamp(0.0, 1.0),
                ((p.y - bounds.y) / h).clamp(0.0, 1.0),
                1.0,
            ),
            _ => (0.5, 0.5, 0.0),
        };
        let ior = theme::ior();
        let thick_norm = ((theme::glass_thickness() - 8.0) / 52.0).clamp(0.0, 1.0);
        let disp = theme::dispersion();
        let tension = theme::corner_tension();
        let opacity = theme::glass_opacity();
        let rim_a = theme::rim_alpha();
        let daylight = if theme::is_daylight() { 1.0 } else { 0.0 };

        let bg = theme::backdrop_color().into_linear();
        let acc = theme::accent().into_linear();
        let glw = theme::glass_glow().into_linear();

        LiquidPrimitive {
            uniforms: [
                w,
                h,
                self.time_secs,
                c_active,
                cx,
                cy,
                ior,
                thick_norm,
                disp,
                tension,
                opacity,
                rim_a,
                daylight,
                bg[0],
                bg[1],
                bg[2],
                acc[0],
                acc[1],
                acc[2],
                1.0,
                glw[0],
                glw[1],
                glw[2],
                1.0,
                self.model_interact[0],
                self.model_interact[1],
                self.model_interact[2],
                self.model_interact[3],
                self.profile_interact[0],
                self.profile_interact[1],
                self.profile_interact[2],
                self.profile_interact[3],
            ],
        }
    }
}

/// Builds the full-viewport WGSL Liquid Glass shader layer.
pub fn backdrop<'a, M: 'a>(
    time_secs: f32,
    cursor_pos: Option<Point>,
    active: bool,
    model_interact: [f32; 4],
    profile_interact: [f32; 4],
) -> Element<'a, M> {
    shader(LiquidBackdrop {
        time_secs,
        cursor_pos,
        active,
        model_interact,
        profile_interact,
    })
    .width(Fill)
    .height(Fill)
    .into()
}

/// Spring-physics integrator for the sliding crystal-lens dock indicator.
#[derive(Debug, Clone)]
pub struct DockSpring {
    pub pos: f32,
    pub vel: f32,
    pub target: f32,
    last_step: Option<Instant>,
}

impl DockSpring {
    pub fn new(initial_idx: usize) -> Self {
        let p = initial_idx as f32;
        Self {
            pos: p,
            vel: 0.0,
            target: p,
            last_step: None,
        }
    }

    pub fn set_target(&mut self, idx: usize, immediate: bool) {
        self.target = idx as f32;
        if immediate {
            self.pos = self.target;
            self.vel = 0.0;
            self.last_step = None;
        } else if self.last_step.is_none() {
            self.last_step = Some(Instant::now());
        }
    }

    pub fn moving(&self) -> bool {
        (self.target - self.pos).abs() > 0.002 || self.vel.abs() > 0.005
    }

    pub fn step(&mut self, immediate: bool) {
        if immediate {
            self.pos = self.target;
            self.vel = 0.0;
            self.last_step = None;
            return;
        }
        let now = Instant::now();
        let dt = self
            .last_step
            .map(|prev| now.duration_since(prev).as_secs_f32().clamp(0.001, 0.05))
            .unwrap_or(1.0 / 60.0);
        self.last_step = Some(now);
        self.step_dt(dt);
    }

    pub fn step_dt(&mut self, dt: f32) {
        let dt = dt.clamp(0.001, 0.05);
        let stiffness = 260.0_f32;
        let damping = 23.0_f32;
        let force = (self.target - self.pos) * stiffness - self.vel * damping;
        self.vel += force * dt;
        self.pos += self.vel * dt;

        if !self.moving() {
            self.pos = self.target;
            self.vel = 0.0;
            self.last_step = None;
        }
    }
}

/// Live 60 FPS cadence & idle-compute telemetry ring buffer.
#[derive(Debug, Clone)]
pub struct Telemetry {
    samples: VecDeque<f32>,
    ticks: VecDeque<Instant>,
    last_frame: Option<Instant>,
    pub last_hz: f32,
}

impl Default for Telemetry {
    fn default() -> Self {
        Self::new()
    }
}

impl Telemetry {
    const CAP: usize = 96;

    pub fn new() -> Self {
        let mut samples = VecDeque::with_capacity(Self::CAP);
        for _ in 0..Self::CAP {
            samples.push_back(0.0);
        }
        Self {
            samples,
            ticks: VecDeque::with_capacity(128),
            last_frame: None,
            last_hz: 0.0,
        }
    }

    pub fn record_frame(&mut self) {
        let now = Instant::now();
        let hz = match self.last_frame {
            Some(prev) => {
                let dt = now.duration_since(prev).as_secs_f32();
                if dt > 0.001 && dt < 0.5 {
                    (1.0 / dt).clamp(1.0, 65.0)
                } else {
                    60.0
                }
            }
            None => 60.0,
        };
        self.last_frame = Some(now);
        self.last_hz = hz;
        self.ticks.push_back(now);
        self.prune_ticks(now);
        self.push_sample(hz);
    }

    pub fn record_idle_tick(&mut self, animating: bool) {
        let now = Instant::now();
        self.prune_ticks(now);
        if !animating {
            self.last_frame = None;
            self.last_hz = 0.0;
            self.push_sample(0.0);
        }
    }

    fn push_sample(&mut self, hz: f32) {
        if self.samples.len() >= Self::CAP {
            self.samples.pop_front();
        }
        self.samples.push_back(hz);
    }

    fn prune_ticks(&mut self, now: Instant) {
        while let Some(&front) = self.ticks.front() {
            if now.duration_since(front).as_secs_f32() > 1.0 {
                self.ticks.pop_front();
            } else {
                break;
            }
        }
    }

    pub fn ticks_per_sec(&self) -> u32 {
        self.ticks.len() as u32
    }

    pub fn peak_hz(&self) -> f32 {
        self.samples.iter().copied().fold(0.0f32, f32::max)
    }

    pub fn samples(&self) -> &VecDeque<f32> {
        &self.samples
    }
}

/// Custom Iced widget rendering a real-time Telemetry Waveform Oscilloscope via `Mesh::Solid` + `fill_quad`.
struct OscilloscopeGraph<'a> {
    samples: &'a VecDeque<f32>,
    accent: Color,
    glow: Color,
    height: f32,
}

impl<'a, Message, Theme, Renderer> Widget<Message, Theme, Renderer> for OscilloscopeGraph<'a>
where
    Renderer: renderer::Renderer + mesh::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(self.height))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, Length::Fill, self.height)
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: iced::mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if bounds.width < 8.0 || bounds.height < 8.0 {
            return;
        }

        // Background + crisp subtle oscilloscope grid
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: Border {
                    color: Color { a: 0.16, ..self.glow },
                    width: 1.0,
                    radius: theme::radius(10.0).into(),
                },
                ..renderer::Quad::default()
            },
            theme::glass_level(1, 0.78),
        );

        let pad_x = 8.0;
        let pad_y = 8.0;
        let inner_w = (bounds.width - pad_x * 2.0).max(1.0);
        let inner_h = (bounds.height - pad_y * 2.0).max(1.0);
        let x0 = bounds.x + pad_x;
        let y0 = bounds.y + pad_y;
        let base_y = y0 + inner_h;

        // Horizontal reference lines (25%, 50%, 75%)
        for frac in [0.25_f32, 0.5, 0.75] {
            let gy = y0 + inner_h * frac;
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle::new(Point::new(x0, gy), Size::new(inner_w, 1.0)),
                    ..renderer::Quad::default()
                },
                Color::from_rgba(1.0, 1.0, 1.0, 0.05),
            );
        }

        let n = self.samples.len();
        if n < 2 {
            return;
        }

        let pts: Vec<[f32; 2]> = self
            .samples
            .iter()
            .enumerate()
            .map(|(i, &hz)| {
                let t = i as f32 / (n - 1) as f32;
                let norm = (hz / 64.0).clamp(0.0, 1.0);
                let x = x0 + t * inner_w;
                let y = base_y - norm * (inner_h - 2.0);
                [x, y]
            })
            .collect();

        // Build filled gradient ribbon under curve + crisp stroke polyline
        let mut fill_verts: Vec<SolidVertex2D> = Vec::with_capacity(n * 2);
        let mut fill_indices: Vec<u32> = Vec::with_capacity((n - 1) * 6);
        let top_c = color::pack(Color { a: 0.28, ..self.accent });
        let bot_c = color::pack(Color { a: 0.02, ..self.accent });

        for (i, &[x, y]) in pts.iter().enumerate() {
            fill_verts.push(SolidVertex2D { position: [x, y], color: top_c });
            fill_verts.push(SolidVertex2D { position: [x, base_y], color: bot_c });
            if i + 1 < n {
                let base = (i * 2) as u32;
                fill_indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
            }
        }

        renderer.draw_mesh(Mesh::Solid {
            buffers: Indexed {
                vertices: fill_verts,
                indices: fill_indices,
            },
            transformation: Transformation::IDENTITY,
            clip_bounds: bounds,
        });

        // Stroke polyline (halo + bright core)
        draw_polyline(renderer, &pts, 3.6, Color { a: 0.24, ..self.glow }, bounds);
        draw_polyline(renderer, &pts, 1.8, self.accent, bounds);

        // Live trailing pulse dot at rightmost sample
        if let Some(&[lx, ly]) = pts.last() {
            let active = self.samples.back().copied().unwrap_or(0.0) > 1.0;
            let dot_col = if active { self.accent } else { theme::DIM };
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle::new(Point::new(lx - 3.5, ly - 3.5), Size::new(7.0, 7.0)),
                    border: Border { radius: 999.0.into(), ..Default::default() },
                    ..renderer::Quad::default()
                },
                dot_col,
            );
        }
    }
}

fn draw_polyline<R: mesh::Renderer>(
    renderer: &mut R,
    pts: &[[f32; 2]],
    thickness: f32,
    col: Color,
    clip_bounds: Rectangle,
) {
    if pts.len() < 2 {
        return;
    }
    let half = thickness * 0.5;
    let packed = color::pack(col);
    let mut vertices: Vec<SolidVertex2D> = Vec::with_capacity((pts.len() - 1) * 4);
    let mut indices: Vec<u32> = Vec::with_capacity((pts.len() - 1) * 6);

    for seg in pts.windows(2) {
        let [x0, y0] = seg[0];
        let [x1, y1] = seg[1];
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-4 {
            continue;
        }
        let nx = -dy / len * half;
        let ny = dx / len * half;
        let base = vertices.len() as u32;
        vertices.push(SolidVertex2D { position: [x0 + nx, y0 + ny], color: packed });
        vertices.push(SolidVertex2D { position: [x0 - nx, y0 - ny], color: packed });
        vertices.push(SolidVertex2D { position: [x1 + nx, y1 + ny], color: packed });
        vertices.push(SolidVertex2D { position: [x1 - nx, y1 - ny], color: packed });
        indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
    }

    if !indices.is_empty() {
        renderer.draw_mesh(Mesh::Solid {
            buffers: Indexed { vertices, indices },
            transformation: Transformation::IDENTITY,
            clip_bounds,
        });
    }
}

/// Renders a live Telemetry Waveform card (compact in Settings, expanded in FPS Lab).
pub fn oscilloscope_card<'a, M: 'a>(
    telemetry: &'a Telemetry,
    perf_mode: &'a str,
    animating: bool,
    height: f32,
) -> Element<'a, M> {
    let ticks = telemetry.ticks_per_sec();
    let peak = telemetry.peak_hz();
    let idle_eco = !animating && perf_mode == "Eco Smart";
    let status_text = if perf_mode == "Low Spec" {
        "LOW SPEC · 0 Hz".to_string()
    } else if idle_eco {
        "0% IDLE COMPUTE · 0 Hz".to_string()
    } else if peak >= 1.0 {
        format!("{ticks} RAF TICKS/S · PEAK {peak:.0} Hz")
    } else {
        format!("{ticks} RAF TICKS/S")
    };
    let status_col = if idle_eco || perf_mode == "Low Spec" {
        theme::OK
    } else {
        theme::accent()
    };

    let head = iced::widget::Row::with_children(vec![
        text("RENDER TELEMETRY").size(11).font(theme::bold()).color(theme::DIM).into(),
        container(
            text(perf_mode)
                .size(10.5)
                .font(theme::bold())
                .color(theme::MUTED)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .padding([2, 8])
        .style(theme::chip)
        .into(),
        container(
            text(status_text)
                .size(10.5)
                .font(theme::bold())
                .color(status_col)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .padding([2, 8])
        .style(theme::chip_accent)
        .into(),
    ])
    .spacing(8)
    .align_y(iced::Center)
    .wrap()
    .vertical_spacing(6.0);

    let graph: Element<'a, M> = Element::new(OscilloscopeGraph {
        samples: telemetry.samples(),
        accent: if idle_eco { theme::OK } else { theme::accent() },
        glow: theme::glass_glow(),
        height,
    });

    container(column![head, graph].spacing(8))
        .padding(12)
        .width(Fill)
        .style(theme::box2)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_spring_settles_smoothly_to_target() {
        let mut s = DockSpring::new(0);
        assert!(!s.moving());
        s.set_target(4, false);
        assert!(s.moving());
        for _ in 0..120 {
            s.step_dt(1.0 / 60.0);
            if !s.moving() {
                break;
            }
        }
        assert!(!s.moving());
        assert!((s.pos - 4.0).abs() < 0.005);
        assert_eq!(s.vel, 0.0);
    }

    #[test]
    fn telemetry_tracks_frames_and_idle_decay() {
        let mut t = Telemetry::new();
        t.record_frame();
        t.record_frame();
        assert!(t.ticks_per_sec() >= 2);
        assert!(t.peak_hz() >= 1.0);
        t.record_idle_tick(false);
        assert_eq!(t.last_hz, 0.0);
    }
}
