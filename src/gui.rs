//! GUI interface for WCM using iced
//!
//! A modern, native GUI for Wayfire configuration
//!
//! REQUIRES: features = ["wgpu", "advanced"] in Cargo.toml

use crate::config::{self, WayfireConfig};
use crate::xml_parser::{self, OptionMeta, OptionType, PluginMeta};

// --- Imports ---
use iced::widget::shader;
// Import wgpu from iced's re-export to ensure version compatibility
use iced::widget::shader::wgpu; 
// Import Viewport needed for shader preparation
use iced::widget::shader::Viewport;

use iced::widget::{
    button, column, container, horizontal_space, row, scrollable,
    slider, stack, text, text_input, toggler, vertical_rule, vertical_space, 
    Column, Container
};
use iced::{
    alignment, color, window, Border, Color, Element, Length, 
    Shadow, Subscription, Task, Theme, Vector, Padding, Rectangle, Point, Size
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;
use std::borrow::Cow;

// --- Colors ---
const BG_BASE: Color = color!(0x21, 0x25, 0x2b, 0.85); 
const BG_SURFACE: Color = color!(0x28, 0x2c, 0x34, 0.6);
const BG_CARD: Color = color!(0x2c, 0x31, 0x3a, 0.8);
const BG_INPUT: Color = color!(0x1b, 0x1f, 0x23, 0.9);
const BG_HOVER: Color = color!(0x3e, 0x44, 0x51, 0.9);

const ACCENT: Color = color!(0x61, 0xaf, 0xef);
const ACCENT_HOVER: Color = color!(0x74, 0xbd, 0xf7); 
const TEXT_PRIMARY: Color = color!(0xe6, 0xe6, 0xe6);
const TEXT_SECONDARY: Color = color!(0x96, 0x9a, 0xa0);
const TEXT_MUTED: Color = color!(0x5c, 0x63, 0x70);

const SUCCESS: Color = color!(0x98, 0xc3, 0x79);
const WARNING: Color = color!(0xe5, 0xc0, 0x7b);

/// Helper to lighten a color
fn lighten(color: Color, amount: f32) -> Color {
    let r = (color.r + amount).min(1.0);
    let g = (color.g + amount).min(1.0);
    let b = (color.b + amount).min(1.0);
    Color { r, g, b, a: color.a }
}

// ==========================================
//      ACTUAL WGPU SHADER IMPLEMENTATION
// ==========================================

// 1. The WGSL Shader Code
// "Cyber-Void" Effect
const SHADER_SOURCE: &str = r#"
struct Uniforms {
    time: f32,
    _padding: f32, 
    resolution: vec2<f32>,
}

@group(0) @binding(0) var<uniform> u: Uniforms;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VertexOutput {
    // Explicit Quad (Triangle Strip)
    // 0: (-1,-1), 1: (1,-1), 2: (-1,1), 3: (1,1)
    var out: VertexOutput;
    let x = f32(i & 1u) * 2.0 - 1.0;
    let y = f32(i / 2u) * 2.0 - 1.0;
    
    // Fill the whole clip space
    out.position = vec4<f32>(x, y, 0.0, 1.0);
    
    // UVs from 0.0 to 1.0
    out.uv = vec2<f32>(x * 0.5 + 0.5, 1.0 - (y * 0.5 + 0.5));
    return out;
}

// Gradient Palette
fn palette(t: f32) -> vec3<f32> {
    let a = vec3<f32>(0.5, 0.5, 0.5);
    let b = vec3<f32>(0.5, 0.5, 0.5);
    let c = vec3<f32>(1.0, 1.0, 1.0);
    let d = vec3<f32>(0.263, 0.416, 0.557); 
    return a + b * cos(6.28318 * (c * t + d));
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // Fix aspect ratio to keep shapes circular
    let aspect = u.resolution.x / u.resolution.y;
    var uv = (in.uv * 2.0 - 1.0);
    uv.x = uv.x * aspect;
    
    var uv0 = uv;
    var finalColor = vec3<f32>(0.0);
    let t = u.time * 0.2;

    // Fractal loop
    for (var i: f32 = 0.0; i < 4.0; i = i + 1.0) {
        uv = fract(uv * 1.5) - 0.5;

        var d = length(uv) * exp(-length(uv0));

        var col = palette(length(uv0) + i * 0.4 + t * 0.4);

        d = sin(d * 8.0 + t) / 8.0;
        d = abs(d);

        // Intensity glow
        d = pow(0.01 / d, 1.2);

        finalColor = finalColor + (col * d);
    }
    
    // Atmosphere
    let bg = vec3<f32>(0.02, 0.02, 0.05); // Deep space base
    finalColor = mix(bg, finalColor, 0.4); // Blend blending

    return vec4<f32>(finalColor, 1.0);
}
"#;

// 2. Uniforms Data Structure
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Uniforms {
    time: f32,
    _padding: f32,
    resolution: [f32; 2],
}

// 3. Pipeline Storage
struct NebulaPipeline {
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    current_bind_group: Option<wgpu::BindGroup>, 
}

// 4. The Primitive
#[derive(Debug)]
struct NebulaPrimitive {
    uniforms: Uniforms,
}

impl shader::Primitive for NebulaPrimitive {
    fn prepare(
        &self,
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        storage: &mut shader::Storage,
        _bounds: &Rectangle,
        _viewport: &Viewport,
    ) {
        if !storage.has::<NebulaPipeline>() {
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Nebula Shader"),
                source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SHADER_SOURCE)),
            });

            let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Nebula Layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });

            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Nebula Pipeline Layout"),
                bind_group_layouts: &[&bind_group_layout],
                push_constant_ranges: &[],
            });

            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Nebula Pipeline"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: "vs_main",
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: "fs_main",
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                // IMPORTANT: Changed to TriangleStrip to allow a 4-vertex quad that fills rect
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip, 
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
            });

            storage.store(NebulaPipeline {
                pipeline,
                bind_group_layout,
                current_bind_group: None,
            });
        }

        let nebula = storage.get_mut::<NebulaPipeline>().unwrap();
        
        use wgpu::util::DeviceExt;
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Uniform Buffer"),
            contents: bytemuck::cast_slice(&[self.uniforms]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Nebula Bind Group"),
            layout: &nebula.bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });

        nebula.current_bind_group = Some(bind_group);
    }

    fn render(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        storage: &shader::Storage,
        target: &wgpu::TextureView,
        _clip_bounds: &Rectangle<u32>, 
    ) {
        if let Some(nebula) = storage.get::<NebulaPipeline>() {
            if let Some(bind_group) = &nebula.current_bind_group {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Nebula Render Pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });

                pass.set_pipeline(&nebula.pipeline);
                pass.set_bind_group(0, bind_group, &[]);
                // Draw 4 vertices (Triangle Strip = 2 triangles = 1 Quad)
                pass.draw(0..4, 0..1); 
            }
        }
    }
}

// --- 5. Shader Program Wrapper ---
struct BackgroundShader {
    start_time: Instant,
}

impl BackgroundShader {
    fn new() -> Self {
        Self { start_time: Instant::now() }
    }
}

impl shader::Program<Message> for BackgroundShader {
    type State = ();
    type Primitive = NebulaPrimitive;

    fn draw(
        &self,
        _state: &Self::State,
        _cursor: iced::mouse::Cursor,
        bounds: Rectangle,
    ) -> Self::Primitive {
        let time = self.start_time.elapsed().as_secs_f32();
        
        NebulaPrimitive {
            uniforms: Uniforms {
                time,
                _padding: 0.0,
                resolution: [bounds.width, bounds.height],
            }
        }
    }
}

// --- Main App Logic ---

pub struct WcmGui {
    categories: Vec<Category>,
    selected_category: usize,
    selected_plugin: usize,
    config: WayfireConfig,
    metadata_path: PathBuf,
    status_message: Option<String>,
    search_query: String,
    background: BackgroundShader,
}

#[derive(Debug, Clone)]
pub struct Category {
    pub name: String,
    pub icon: String,
    pub plugins: Vec<PluginState>,
}

#[derive(Debug, Clone)]
pub struct PluginState {
    pub meta: PluginMeta,
    pub enabled: bool,
    pub settings: Vec<SettingState>,
}

#[derive(Debug, Clone)]
pub struct SettingState {
    pub meta: OptionMeta,
    pub current_value: String,
    pub modified: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    SelectCategory(usize),
    SelectPlugin(usize),
    TogglePlugin(usize),
    ToggleBoolSetting(usize),
    UpdateIntSetting(usize, i32),
    UpdateFloatSetting(usize, f32),
    UpdateStringSetting(usize, String),
    UpdateDropdown(usize, String),
    SearchChanged(String),
    Save,
    Reload,
    Quit,
    Tick(Instant),
}

impl WcmGui {
    pub fn new(metadata_path: PathBuf, config_path: Option<PathBuf>) -> Result<Self, anyhow::Error> {
        let plugins = xml_parser::parse_metadata_dir(&metadata_path)?;
        let config = WayfireConfig::load(config_path.as_deref())?;
        let categories = Self::build_categories(&plugins, &config);

        Ok(Self {
            categories,
            selected_category: 0,
            selected_plugin: 0,
            config,
            metadata_path,
            status_message: None,
            search_query: String::new(),
            background: BackgroundShader::new(),
        })
    }

    fn build_categories(plugins: &[PluginMeta], config: &WayfireConfig) -> Vec<Category> {
        let mut category_map: HashMap<String, Vec<PluginMeta>> = HashMap::new();
        for plugin in plugins {
            let cat_name = if plugin.category.is_empty() { "Uncategorized".to_string() } else { plugin.category.clone() };
            category_map.entry(cat_name).or_default().push(plugin.clone());
        }
        let mut categories: Vec<Category> = category_map.into_iter().map(|(name, plugins)| {
            let icon = xml_parser::get_category_icon(&name).to_string();
            let plugin_states: Vec<PluginState> = plugins.into_iter().map(|meta| {
                let enabled = config.is_plugin_enabled(&meta.name);
                let settings = Self::build_settings(&meta, config);
                PluginState { meta, enabled, settings }
            }).collect();
            Category { name, icon, plugins: plugin_states }
        }).collect();
        let category_order = vec!["Core", "General", "Window Management", "Desktop", "Shell", "Effects", "Input", "Utility", "Accessibility"];
        categories.sort_by(|a, b| {
            let a_idx = category_order.iter().position(|c| c.eq_ignore_ascii_case(&a.name)).unwrap_or(100);
            let b_idx = category_order.iter().position(|c| c.eq_ignore_ascii_case(&b.name)).unwrap_or(100);
            a_idx.cmp(&b_idx).then_with(|| a.name.cmp(&b.name))
        });
        categories
    }

    fn build_settings(plugin: &PluginMeta, config: &WayfireConfig) -> Vec<SettingState> {
        plugin.options.iter().map(|opt| {
            let current_value = config.get_option(&plugin.name, &opt.name).unwrap_or_else(|| opt.default.clone());
            SettingState { meta: opt.clone(), current_value, modified: false }
        }).collect()
    }

    fn current_plugins(&self) -> &[PluginState] {
        self.categories.get(self.selected_category).map(|c| c.plugins.as_slice()).unwrap_or(&[])
    }

    fn current_plugin(&self) -> Option<&PluginState> {
        self.categories.get(self.selected_category)?.plugins.get(self.selected_plugin)
    }

    fn current_plugin_mut(&mut self) -> Option<&mut PluginState> {
        self.categories.get_mut(self.selected_category)?.plugins.get_mut(self.selected_plugin)
    }

    pub fn title(&self) -> String {
        let modified = if self.config.is_modified() { " •" } else { "" };
        format!("Wayfire Config{}", modified)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick(_) => Task::none(),
            Message::SelectCategory(idx) => { self.selected_category = idx; self.selected_plugin = 0; Task::none() }
            Message::SelectPlugin(idx) => { self.selected_plugin = idx; Task::none() }
            Message::TogglePlugin(idx) => {
                if let Some(cat) = self.categories.get_mut(self.selected_category) {
                    if let Some(plugin) = cat.plugins.get_mut(idx) {
                        if plugin.meta.name == "core" || plugin.meta.name == "input" {
                            self.status_message = Some(format!("{} cannot be disabled", plugin.meta.name));
                            return Task::none();
                        }
                        plugin.enabled = !plugin.enabled;
                        self.config.set_plugin_enabled(&plugin.meta.name, plugin.enabled);
                        self.status_message = Some(format!("{}: {}", if plugin.enabled { "Enabled" } else { "Disabled" }, plugin.meta.name));
                    }
                }
                Task::none()
            }
            Message::ToggleBoolSetting(idx) => {
                let update = if let Some(plugin) = self.current_plugin_mut() {
                    if let Some(setting) = plugin.settings.get_mut(idx) {
                        let new_val = !config::parse_bool(&setting.current_value);
                        setting.current_value = if new_val { "true" } else { "false" }.to_string();
                        setting.modified = true;
                        Some((plugin.meta.name.clone(), setting.meta.name.clone(), setting.current_value.clone()))
                    } else { None }
                } else { None };
                if let Some((p, s, v)) = update { self.config.set_option(&p, &s, &v); }
                Task::none()
            }
            Message::UpdateIntSetting(idx, value) => {
                let update = if let Some(plugin) = self.current_plugin_mut() {
                     if let Some(setting) = plugin.settings.get_mut(idx) {
                        setting.current_value = value.to_string();
                        setting.modified = true;
                        Some((plugin.meta.name.clone(), setting.meta.name.clone(), setting.current_value.clone()))
                     } else { None }
                } else { None };
                if let Some((p, s, v)) = update { self.config.set_option(&p, &s, &v); }
                Task::none()
            }
            Message::UpdateFloatSetting(idx, value) => {
                let update = if let Some(plugin) = self.current_plugin_mut() {
                     if let Some(setting) = plugin.settings.get_mut(idx) {
                        setting.current_value = format!("{:.2}", value);
                        setting.modified = true;
                        Some((plugin.meta.name.clone(), setting.meta.name.clone(), setting.current_value.clone()))
                     } else { None }
                } else { None };
                if let Some((p, s, v)) = update { self.config.set_option(&p, &s, &v); }
                Task::none()
            }
            Message::UpdateStringSetting(idx, value) => {
                let update = if let Some(plugin) = self.current_plugin_mut() {
                     if let Some(setting) = plugin.settings.get_mut(idx) {
                        setting.current_value = value;
                        setting.modified = true;
                        Some((plugin.meta.name.clone(), setting.meta.name.clone(), setting.current_value.clone()))
                     } else { None }
                } else { None };
                if let Some((p, s, v)) = update { self.config.set_option(&p, &s, &v); }
                Task::none()
            }
            Message::UpdateDropdown(idx, value) => {
                let update = if let Some(plugin) = self.current_plugin_mut() {
                     if let Some(setting) = plugin.settings.get_mut(idx) {
                        setting.current_value = value;
                        setting.modified = true;
                        Some((plugin.meta.name.clone(), setting.meta.name.clone(), setting.current_value.clone()))
                     } else { None }
                } else { None };
                if let Some((p, s, v)) = update { self.config.set_option(&p, &s, &v); }
                Task::none()
            }
            Message::SearchChanged(query) => { self.search_query = query; Task::none() }
            Message::Save => {
                match self.config.save() {
                    Ok(_) => self.status_message = Some("Settings saved successfully.".to_string()),
                    Err(e) => self.status_message = Some(format!("Save failed: {}", e)),
                }
                Task::none()
            }
            Message::Reload => {
                if let Ok(plugins) = xml_parser::parse_metadata_dir(&self.metadata_path) {
                    if self.config.reload().is_ok() {
                        self.categories = Self::build_categories(&plugins, &self.config);
                        self.status_message = Some("Configuration reloaded.".to_string());
                    }
                }
                Task::none()
            }
            Message::Quit => { std::process::exit(0); }
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        window::frames().map(Message::Tick)
    }

    pub fn view(&self) -> Element<Message> {
        let header = self.view_header();
        
        let content_layer = row![
            self.view_categories(),
            vertical_rule(1).style(|_| iced::widget::rule::Style { 
                color: BG_INPUT, width: 1, radius: 0.0.into(), fill_mode: iced::widget::rule::FillMode::Full 
            }),
            self.view_plugins(),
            self.view_settings(),
        ]
        .spacing(0)
        .height(Length::Fill);

        let main_interface = column![header, content_layer]
            .spacing(0)
            .width(Length::Fill)
            .height(Length::Fill);

        // --- Shader Widget ---
        let background = shader::Shader::new(&self.background)
            .width(Length::Fill)
            .height(Length::Fill);

        stack![
            background,
            container(main_interface)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_theme| container::Style::default())
        ].into()
    }

    fn view_header(&self) -> Element<Message> {
        let title = row![
            text("WCM").size(24).font(iced::Font::MONOSPACE).color(ACCENT),
            text("Wayfire Config").size(18).color(TEXT_SECONDARY),
        ].spacing(10).align_y(alignment::Vertical::Center);

        let search = text_input("Search plugins...", &self.search_query)
            .on_input(Message::SearchChanged)
            .padding(Padding { top: 8.0, right: 12.0, bottom: 8.0, left: 12.0 })
            .width(Length::Fixed(300.0))
            .style(|_theme, status| {
                let border_color = if status == text_input::Status::Focused { ACCENT } else { color!(0,0,0,0.0) };
                text_input::Style {
                    background: BG_INPUT.into(),
                    border: Border { color: border_color, width: 1.0, radius: 8.0.into() },
                    icon: TEXT_SECONDARY,
                    placeholder: TEXT_MUTED,
                    value: TEXT_PRIMARY,
                    selection: ACCENT,
                }
            });

        let header_btn = |label, msg, is_primary| {
            button(text(label).color(if is_primary { BG_BASE } else { TEXT_PRIMARY }))
                .on_press(msg)
                .padding(Padding { top: 8.0, right: 20.0, bottom: 8.0, left: 20.0 })
                .style(move |_theme, status| {
                    let bg = if is_primary {
                        if status == button::Status::Hovered { ACCENT_HOVER } else { ACCENT }
                    } else {
                        if status == button::Status::Hovered { BG_HOVER } else { BG_SURFACE }
                    };
                    button::Style {
                        background: Some(bg.into()),
                        text_color: if is_primary { BG_BASE } else { TEXT_PRIMARY },
                        border: Border::default().rounded(8),
                        ..Default::default()
                    }
                })
        };

        let status = if let Some(msg) = &self.status_message {
            text(msg).color(SUCCESS).size(14)
        } else {
            text("").size(14)
        };

        let header_row = row![
            title,
            horizontal_space(),
            status,
            horizontal_space(),
            search,
            header_btn("Reload", Message::Reload, false),
            header_btn("Save", Message::Save, true),
        ]
        .spacing(16)
        .padding(Padding { top: 16.0, right: 24.0, bottom: 16.0, left: 24.0 })
        .align_y(alignment::Vertical::Center);

        container(header_row)
            .width(Length::Fill)
            .style(|_theme| container::Style {
                background: Some(BG_BASE.into()),
                border: Border { color: BG_INPUT, width: 1.0, radius: 0.0.into() },
                ..Default::default()
            })
            .into()
    }

    fn view_categories(&self) -> Element<Message> {
        let mut items = Column::new().spacing(4).padding(Padding { top: 10.0, right: 10.0, bottom: 10.0, left: 10.0 });
        for (idx, cat) in self.categories.iter().enumerate() {
            let enabled_count = cat.plugins.iter().filter(|p| p.enabled).count();
            let total = cat.plugins.len();
            let is_selected = idx == self.selected_category;
            let label = column![
                row![text(&cat.icon).width(Length::Fixed(20.0)).center(), text(&cat.name).size(15)].spacing(10),
                text(format!("{} / {} enabled", enabled_count, total)).size(12).color(if is_selected { iced::Color { a: 0.8, ..ACCENT } } else { TEXT_MUTED })
            ].spacing(2);
            let btn = button(label)
                .on_press(Message::SelectCategory(idx))
                .width(Length::Fill)
                .padding(Padding { top: 12.0, right: 16.0, bottom: 12.0, left: 16.0 })
                .style(move |_theme, status| {
                    let bg = if is_selected { BG_SURFACE } else if status == button::Status::Hovered { BG_HOVER } else { color!(0,0,0,0.0) };
                    button::Style {
                        background: Some(bg.into()),
                        text_color: if is_selected { ACCENT } else { TEXT_SECONDARY },
                        border: Border { color: if is_selected { ACCENT } else { color!(0,0,0,0.0) }, width: 0.0, radius: 8.0.into() },
                        ..Default::default()
                    }
                });
            items = items.push(btn);
        }
        let header = container(text("CATEGORIES").size(12).font(iced::Font::MONOSPACE).color(TEXT_MUTED)).padding(Padding { top: 20.0, right: 16.0, bottom: 10.0, left: 16.0 });
        let content = column![header, items].spacing(0);
        container(scrollable(content)).width(Length::Fixed(240.0)).height(Length::Fill).style(|_theme| container::Style { background: Some(BG_BASE.into()), ..Default::default() }).into()
    }

    fn view_plugins(&self) -> Element<Message> {
        let plugins = self.current_plugins();
        let mut items = Column::new().spacing(4).padding(10);
        for (idx, plugin) in plugins.iter().enumerate() {
            if !self.search_query.is_empty() { let query = self.search_query.to_lowercase(); if !plugin.meta.name.to_lowercase().contains(&query) { continue; } }
            let is_selected = idx == self.selected_plugin;
            let is_locked = plugin.meta.name == "core" || plugin.meta.name == "input";
            let (status_icon, status_color) = if is_locked { ("🔒", TEXT_SECONDARY) } else if plugin.enabled { ("●", SUCCESS) } else { ("○", TEXT_MUTED) };
            let label_row = row![text(status_icon).color(status_color).size(12), text(&plugin.meta.name).size(14)].spacing(12).align_y(alignment::Vertical::Center);
            let btn = button(label_row).on_press(Message::SelectPlugin(idx)).width(Length::Fill).padding(Padding { top: 12.0, right: 16.0, bottom: 12.0, left: 16.0 }).style(move |_theme, status| { let bg = if is_selected { BG_HOVER } else if status == button::Status::Hovered { BG_HOVER } else { color!(0,0,0,0.0) }; button::Style { background: Some(bg.into()), text_color: if is_selected { TEXT_PRIMARY } else { TEXT_SECONDARY }, border: Border::default().rounded(8), ..Default::default() } });
            items = items.push(btn);
        }
        let cat_name = self.categories.get(self.selected_category).map(|c| c.name.as_str()).unwrap_or("Plugins");
        let header = container(text(cat_name.to_uppercase()).size(12).font(iced::Font::MONOSPACE).color(TEXT_MUTED)).padding(Padding { top: 20.0, right: 16.0, bottom: 10.0, left: 16.0 });
        let content = column![header, items].spacing(0);
        container(scrollable(content)).width(Length::Fixed(280.0)).height(Length::Fill).style(|_theme| container::Style { background: Some(BG_SURFACE.into()), ..Default::default() }).into()
    }

    fn view_settings(&self) -> Element<Message> {
        let Some(plugin) = self.current_plugin() else { return container(text("Select a plugin to configure").color(TEXT_MUTED).size(18)).width(Length::Fill).height(Length::Fill).center_x(Length::Fill).center_y(Length::Fill).style(|_theme| container::Style { background: Some(BG_SURFACE.into()), ..Default::default() }).into(); };
        let is_locked = plugin.meta.name == "core" || plugin.meta.name == "input";
        let toggle_btn: Element<Message> = if is_locked { <Container<'_, Message, Theme, _> as Into<Element<'_, Message, Theme, _>>>::into(container(text("Always Active").color(TEXT_MUTED).size(12)).padding(Padding { top: 6.0, right: 12.0, bottom: 6.0, left: 12.0 }).style(|_theme: &Theme| container::Style { background: Some(BG_INPUT.into()), border: Border::default().rounded(20), ..Default::default() })) } else { let (label, bg, fg) = if plugin.enabled { ("Enabled", SUCCESS, BG_BASE) } else { ("Disabled", BG_INPUT, TEXT_SECONDARY) }; button(text(label).color(fg).size(14)).on_press(Message::TogglePlugin(self.selected_plugin)).padding(Padding { top: 8.0, right: 20.0, bottom: 8.0, left: 20.0 }).style(move |_theme, _status| button::Style { background: Some(bg.into()), text_color: fg, border: Border::default().rounded(20), ..Default::default() }).into() };
        let plugin_header = row![column![text(&plugin.meta.name).size(24).color(TEXT_PRIMARY), text(if plugin.enabled { "Active" } else { "Inactive" }).size(14).color(if plugin.enabled { SUCCESS } else { TEXT_MUTED })], horizontal_space(), toggle_btn].spacing(12).align_y(alignment::Vertical::Center).padding(Padding { top: 30.0, right: 40.0, bottom: 30.0, left: 40.0 });
        let mut settings_list = Column::new().spacing(16).padding(Padding { top: 0.0, right: 40.0, bottom: 40.0, left: 40.0 });
        for (idx, setting) in plugin.settings.iter().enumerate() { let setting_widget = self.view_setting(idx, setting); settings_list = settings_list.push(setting_widget); }
        let content = column![plugin_header, scrollable(settings_list).height(Length::Fill)].spacing(0);
        container(content).width(Length::Fill).height(Length::Fill).style(|_theme| container::Style { background: Some(BG_SURFACE.into()), ..Default::default() }).into()
    }

    fn view_setting<'a>(&'a self, idx: usize, setting: &'a SettingState) -> Element<'a, Message> {
        let label = row![text(&setting.meta.name).color(TEXT_PRIMARY).size(16), if setting.modified { text("• modified").color(WARNING).size(12) } else { text("").size(12) }].spacing(8).align_y(alignment::Vertical::Center);
        let desc_text = if setting.meta.description.is_empty() { "No description available".to_string() } else { setting.meta.description.clone() };
        let description = text(desc_text).color(TEXT_SECONDARY).size(13);
        let control: Element<'a, Message> = match &setting.meta.option_type {
            OptionType::Bool => { let is_on = config::parse_bool(&setting.current_value); row![horizontal_space(), toggler(is_on).on_toggle(move |_| Message::ToggleBoolSetting(idx)).size(24).style(move |_theme, _status| toggler::Style { background: BG_INPUT, background_border_color: BG_INPUT, background_border_width: 1.0, foreground: if is_on { ACCENT } else { TEXT_SECONDARY }, foreground_border_color: color!(0,0,0,0.0), foreground_border_width: 0.0 })].into() }
            OptionType::Int => { let value: i32 = setting.current_value.parse().unwrap_or(0); let min = setting.meta.min.unwrap_or(0.0) as i32; let max = setting.meta.max.unwrap_or(100.0) as i32; column![row![text(format!("{}", value)).color(ACCENT).size(14), horizontal_space(), text(format!("(min: {}, max: {})", min, max)).color(TEXT_MUTED).size(12)], slider(min..=max, value, move |v| Message::UpdateIntSetting(idx, v)).step(1).style(|_theme, _status| slider::Style { rail: slider::Rail { backgrounds: (ACCENT.into(), BG_INPUT.into()), width: 4.0, border: Border::default().rounded(2) }, handle: slider::Handle { shape: slider::HandleShape::Circle { radius: 8.0 }, background: ACCENT.into(), border_width: 0.0, border_color: color!(0,0,0,0.0) } })].spacing(8).into() }
            OptionType::Double => { let value: f32 = setting.current_value.parse().unwrap_or(0.0); let min = setting.meta.min.unwrap_or(0.0) as f32; let max = setting.meta.max.unwrap_or(1.0) as f32; column![row![text(format!("{:.2}", value)).color(ACCENT).size(14), horizontal_space(), text(format!("(min: {:.1}, max: {:.1})", min, max)).color(TEXT_MUTED).size(12)], slider(min..=max, value, move |v| Message::UpdateFloatSetting(idx, v)).step(0.01).style(|_theme, _status| slider::Style { rail: slider::Rail { backgrounds: (ACCENT.into(), BG_INPUT.into()), width: 4.0, border: Border::default().rounded(2) }, handle: slider::Handle { shape: slider::HandleShape::Circle { radius: 8.0 }, background: ACCENT.into(), border_width: 0.0, border_color: color!(0,0,0,0.0) } })].spacing(8).into() }
            _ => { let val = setting.current_value.clone(); text_input("", &val).on_input(move |v| Message::UpdateStringSetting(idx, v)).padding(10).style(|_theme, status| { let border_color = if status == text_input::Status::Focused { ACCENT } else { color!(0,0,0,0.0) }; text_input::Style { background: BG_INPUT.into(), border: Border { color: border_color, width: 1.0, radius: 6.0.into() }, icon: TEXT_SECONDARY, placeholder: TEXT_MUTED, value: TEXT_PRIMARY, selection: ACCENT } }).into() }
        };
        let setting_column = column![label, description, vertical_space().height(4), control].spacing(6);
        container(setting_column).width(Length::Fill).padding(20).style(|_theme| container::Style { background: Some(BG_CARD.into()), border: Border { color: color!(0,0,0,0.0), width: 0.0, radius: 12.0.into() }, shadow: Shadow { color: color!(0.0, 0.0, 0.0, 0.2), offset: Vector::new(0.0, 2.0), blur_radius: 4.0 }, ..Default::default() }).into()
    }

    pub fn theme(&self) -> Theme {
        Theme::Dark
    }
}

pub fn run_gui(metadata_path: PathBuf, config_path: Option<PathBuf>) -> iced::Result {
    let settings = iced::window::Settings { size: iced::Size::new(1280.0, 800.0), min_size: Some(iced::Size::new(900.0, 600.0)), ..Default::default() };
    iced::application(WcmGui::title, WcmGui::update, WcmGui::view).theme(WcmGui::theme).subscription(WcmGui::subscription).window(settings).run_with(move || { let app = WcmGui::new(metadata_path.clone(), config_path.clone()).expect("Failed to initialize app"); (app, Task::none()) })
}
