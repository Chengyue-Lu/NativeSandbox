use std::{
    collections::BTreeMap,
    fs::OpenOptions,
    path::Path,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use bytemuck::{Pod, Zeroable};
use engine_core::{
    BlockPosition, DenseSection, OutputBin, Player, RayHit, Season, SectionPosition,
    WORLD_DAY_TICKS, Weather, WeatherKind, World, lighting::LightLevel, precipitation_floor,
};
use glam::{Mat4, Vec3};
use wgpu::{CurrentSurfaceTexture, util::DeviceExt};
use winit::window::Window;

use crate::{
    actor::{ActorVertex, HeldItemMeshes},
    font,
    gpu_profile::GpuProfile,
    hud::HudVertex,
    light,
    materials::{
        self, LARGE_ICON_BYTES, LARGE_ICON_EDGE, LargeIcons, PLAYER_SKIN_TILES, PlayerSkin,
        TILE_BYTES, TILE_EDGE, TILE_LAYERS,
    },
    mesh::{
        EntityInstance, MountedItemMeshes, VaporInstance, Vertex, bin_model, entity_cube,
        wooden_box_model,
    },
    profile::{self, FrameStamp},
    resource_pack::{PackPixels, SurfaceAnimation},
    view::{DEFAULT_RADIUS, DistanceFog, Frustum, Interest},
};

type GraphicResult<T> = Result<T, Box<dyn std::error::Error>>;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;
// Keep the atlas within the portable 256-layer texture-array limit.
const TILES_PER_SLICE: u32 = 16;
const MATERIAL_EXTENT: wgpu::Extent3d = wgpu::Extent3d {
    width: LARGE_ICON_EDGE * TILES_PER_SLICE,
    height: LARGE_ICON_EDGE,
    depth_or_array_layers: (TILE_LAYERS + 2 * PLAYER_SKIN_TILES).div_ceil(TILES_PER_SLICE),
};
const _: () = {
    let limits = wgpu::Limits::downlevel_defaults();
    assert!(MATERIAL_EXTENT.depth_or_array_layers <= limits.max_texture_array_layers);
    assert!(MATERIAL_EXTENT.width <= limits.max_texture_dimension_2d);
};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct View {
    projection_view: [[f32; 4]; 4],
    sky_direction: [[f32; 4]; 4],
    selection_min: [f32; 4],
    selection_max: [f32; 4],
    viewport: [f32; 4],
    lighting: [f32; 4],
    clock: [f32; 4],
    fog_camera: [f32; 4],
    mining: [f32; 4],
}

#[derive(Clone, Copy, PartialEq)]
enum PassDepth {
    Write,
    ReadOnly,
    ReadOnlyDoubleSided,
    Overlay,
    WriteDoubleSided,
    Outline,
}

struct SectionGeometry {
    solid: Option<(wgpu::Buffer, u32)>,
    blended: Option<BlendedSection>,
    light: Vec<LightLevel>,
}

struct BlendedSection {
    revision: u64,
    vertices: Vec<Vertex>,
    centers: Vec<Vec3>,
}

#[derive(Default)]
struct BlendedBatch {
    sources: Vec<(SectionPosition, u64)>,
    centers: Vec<Vec3>,
    vertices: Vec<Vertex>,
    order: Vec<(f32, u32)>,
    indices: Vec<u32>,
    pose: Option<[u32; 6]>,
    vertex_buffer: DynamicBuffer,
    index_buffer: DynamicBuffer,
}

impl BlendedBatch {
    fn prepare<'a>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        player: Player,
        sources: impl Iterator<Item = (SectionPosition, &'a BlendedSection)> + Clone,
    ) -> Option<(&wgpu::Buffer, &wgpu::Buffer, u32)> {
        if !sources
            .clone()
            .map(|(position, mesh)| (position, mesh.revision))
            .eq(self.sources.iter().copied())
        {
            self.sources.clear();
            self.centers.clear();
            self.vertices.clear();
            for (position, mesh) in sources {
                self.sources.push((position, mesh.revision));
                self.centers.extend_from_slice(&mesh.centers);
                // The previous path submitted only complete six-vertex faces.
                self.vertices
                    .extend_from_slice(&mesh.vertices[..mesh.centers.len() * 6]);
            }
            self.vertex_buffer.write(device, queue, &self.vertices);
            self.pose = None;
        }
        if self.centers.is_empty() {
            return None;
        }

        let eye = player.eye();
        let axis = player.direction();
        let [x, y, z] = eye.map(f32::to_bits);
        let [dx, dy, dz] = axis.map(f32::to_bits);
        let pose = [x, y, z, dx, dy, dz];
        if self.pose != Some(pose) {
            sort_blended_faces(
                &self.centers,
                Vec3::from_slice(&eye),
                Vec3::from_slice(&axis),
                &mut self.order,
                &mut self.indices,
            );
            self.index_buffer
                .upload(device, queue, &self.indices, wgpu::BufferUsages::INDEX);
            self.pose = Some(pose);
        }
        Some((
            self.vertex_buffer
                .buffer
                .as_ref()
                .expect("blended vertex storage"),
            self.index_buffer
                .buffer
                .as_ref()
                .expect("blended index storage"),
            self.indices.len() as u32,
        ))
    }
}

fn sort_blended_faces(
    centers: &[Vec3],
    eye: Vec3,
    axis: Vec3,
    order: &mut Vec<(f32, u32)>,
    indices: &mut Vec<u32>,
) {
    order.clear();
    order.extend(
        centers
            .iter()
            .enumerate()
            .map(|(face, &center)| ((center - eye).dot(axis), face as u32 * 6)),
    );
    // Equal depths keep the section and face order of the original stable sort.
    order.sort_unstable_by(|left, right| {
        right
            .0
            .total_cmp(&left.0)
            .then_with(|| left.1.cmp(&right.1))
    });
    indices.clear();
    for &(_, first) in order.iter() {
        indices.extend([first, first + 1, first + 2, first + 3, first + 4, first + 5]);
    }
}

#[derive(Clone, Copy, Default)]
pub struct PresentTiming {
    pub acquire_us: u64,
    pub submit_present_us: u64,
    pub surface_misses: u64,
    pub failed_acquire_us: u64,
    pub prepare_us: u64,
    pub cull_us: u64,
    pub blend_us: u64,
    pub encode_us: u64,
}

#[derive(Clone, Copy, Default)]
pub struct FrameWork {
    pub draws: u64,
    pub instances: u64,
    pub triangles: u64,
    pub buffer_creates: u64,
    pub vertex_upload_bytes: u64,
    pub section_upload_bytes: u64,
    pub blend_upload_bytes: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BinInstance {
    origin: [f32; 3],
    progress: [f32; 2],
    facing: u32,
    light: [u32; 2],
}

impl SectionGeometry {
    fn bytes(&self) -> u64 {
        self.solid.as_ref().map_or(0, |(buffer, _)| buffer.size())
            + self.blended.as_ref().map_or(0, |mesh| {
                std::mem::size_of_val(mesh.vertices.as_slice()) as u64
            })
    }
}

pub struct Renderer {
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    window: Arc<Window>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    depth: wgpu::TextureView,
    terrain: wgpu::RenderPipeline,
    sky: wgpu::RenderPipeline,
    entity_pipeline: wgpu::RenderPipeline,
    entity_cube: wgpu::Buffer,
    bin_pipeline: wgpu::RenderPipeline,
    bin_geometry: wgpu::Buffer,
    bin_vertices: u32,
    box_vertices: u32,
    translucent: wgpu::RenderPipeline,
    precipitation: wgpu::RenderPipeline,
    vapor: wgpu::RenderPipeline,
    vapor_buffer: DynamicBuffer,
    precipitation_buffer: DynamicBuffer,
    precipitation_columns: Vec<[f32; 4]>,
    precipitation_sample: Option<([i32; 3], u64)>,
    crosshair: wgpu::RenderPipeline,
    outline: wgpu::RenderPipeline,
    hud: wgpu::RenderPipeline,
    hands: wgpu::RenderPipeline,
    avatar: wgpu::RenderPipeline,
    hud_buffer: DynamicBuffer,
    hand_buffer: DynamicBuffer,
    avatar_buffer: DynamicBuffer,
    drop_buffer: DynamicBuffer,
    bin_buffer: DynamicBuffer,
    bin_instances: Vec<BinInstance>,
    box_instances: Vec<BinInstance>,
    moving_lids: usize,
    blend_batch: BlendedBatch,
    blend_revision: u64,
    blended_faces: usize,
    view: wgpu::Buffer,
    binding: wgpu::BindGroup,
    tiles: wgpu::Texture,
    glyphs: wgpu::Texture,
    glyph_upload: Option<font::Upload>,
    held_items: HeldItemMeshes,
    mounted_items: Arc<MountedItemMeshes>,
    material_revision: u64,
    surface_animations: Vec<(Vec<u32>, SurfaceAnimation, Option<usize>)>,
    sections: BTreeMap<SectionPosition, SectionGeometry>,
    section_bytes: u64,
    render_radius: u32,
    visible_sections: usize,
    daylight: f32,
    flat_lighting: bool,
    animation_tick: (u64, f32),
    weather: Weather,
    minimized: bool,
    recovering_surface: bool,
    capture_supported: bool,
    measure_present: bool,
    present_timing: PresentTiming,
    missed_surfaces: (u64, u64),
    gpu_profile: Option<GpuProfile>,
    frame_work: FrameWork,
    section_traffic: (u64, u64),
}

impl Renderer {
    pub fn new(
        window: Arc<Window>,
        vsync: bool,
        profile: profile::WindowConfig,
    ) -> GraphicResult<Self> {
        if let Some(requested) = wgpu::Backends::from_env() {
            let available = requested & (wgpu::Backends::DX12 | wgpu::Backends::VULKAN);
            if available.is_empty() {
                return Err("WGPU_BACKEND must select dx12 or vulkan for this client".into());
            }
            return Self::with_backend(window, available, vsync, profile);
        }
        match Self::with_backend(window.clone(), wgpu::Backends::DX12, vsync, profile) {
            Ok(renderer) => Ok(renderer),
            Err(dx12) => Self::with_backend(window, wgpu::Backends::VULKAN, vsync, profile)
                .map_err(|vulkan| format!("DX12: {dx12}; Vulkan: {vulkan}").into()),
        }
    }

    fn with_backend(
        window: Arc<Window>,
        backends: wgpu::Backends,
        vsync: bool,
        profile: profile::WindowConfig,
    ) -> GraphicResult<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))?;
        let timestamp_query =
            profile.gpu && adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        if profile.gpu && !timestamp_query {
            eprintln!("GPU timestamps unavailable on the selected adapter");
        }
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                required_features: if timestamp_query {
                    wgpu::Features::TIMESTAMP_QUERY
                } else {
                    wgpu::Features::empty()
                },
                ..Default::default()
            }))?;
        let gpu_profile = timestamp_query.then(|| GpuProfile::new(&device, &queue));
        let size = window.inner_size();
        let capture_supported = surface
            .get_capabilities(&adapter)
            .usages
            .contains(wgpu::TextureUsages::COPY_SRC);
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("display surface has no compatible configuration")?;
        if vsync {
            config.present_mode = wgpu::PresentMode::Fifo;
            config.desired_maximum_frame_latency = 1;
        } else if profile.uncapped {
            if !surface
                .get_capabilities(&adapter)
                .present_modes
                .contains(&wgpu::PresentMode::Immediate)
            {
                return Err("Immediate presentation is unavailable on this adapter".into());
            }
            config.present_mode = wgpu::PresentMode::Immediate;
        }
        surface.configure(&device, &config);
        let depth = depth_texture(&device, config.width, config.height);
        let view = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera and selection"),
            size: size_of::<View>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    count: None,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    count: None,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    count: None,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    count: None,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                },
            ],
        });
        let tiles = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("block material tiles"),
            size: MATERIAL_EXTENT,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let tile_view = tiles.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let tile_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let default_tiles = materials::default_pixels();
        let large_icons = materials::default_large_icons();
        upload_tiles(&queue, &tiles, &default_tiles, &large_icons);
        let held_items = HeldItemMeshes::from_pixels(&default_tiles, &large_icons);
        let mounted_items = Arc::new(MountedItemMeshes::from_pixels(&default_tiles, &large_icons));
        let glyph_extent = wgpu::Extent3d {
            width: font::ATLAS_EDGE,
            height: font::ATLAS_EDGE,
            depth_or_array_layers: 1,
        };
        let glyphs = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("UI glyph coverage"),
            size: glyph_extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut glyph_upload = None;
        font::upload(&queue, &glyphs, &mut glyph_upload);
        let glyph_view = glyphs.create_view(&Default::default());
        let binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: view.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&tile_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&tile_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&glyph_view),
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let scene_source = format!(
            "const TILES_PER_SLICE: u32 = {TILES_PER_SLICE}u;\nconst MATERIAL_TILE_EDGE: u32 = {LARGE_ICON_EDGE}u;\n{}",
            include_str!("scene.wgsl")
        );
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scene.wgsl"),
            source: wgpu::ShaderSource::Wgsl(scene_source.into()),
        });
        let vertex_layout = [wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32, 2 => Float32x2, 3 => Uint32, 4 => Uint32],
        }];
        let hud_layout = [wgpu::VertexBufferLayout {
            array_stride: size_of::<HudVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4, 2 => Float32x2, 3 => Uint32],
        }];
        let hand_layout = [wgpu::VertexBufferLayout {
            array_stride: size_of::<ActorVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x2, 3 => Uint32],
        }];
        let target = [Some(wgpu::ColorTargetState {
            format: config.format,
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let pipeline = |vertex, fragment, buffers, depth: PassDepth| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(vertex),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    buffers,
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    targets: &target,
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    cull_mode: matches!(depth, PassDepth::Write | PassDepth::ReadOnly)
                        .then_some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(matches!(
                        depth,
                        PassDepth::Write | PassDepth::WriteDoubleSided
                    )),
                    depth_compare: Some(if depth == PassDepth::Overlay {
                        wgpu::CompareFunction::Always
                    } else {
                        wgpu::CompareFunction::Less
                    }),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let terrain = pipeline(
            "terrain_vertex",
            "terrain_fragment",
            &vertex_layout,
            PassDepth::Write,
        );
        let sky = pipeline("sky_vertex", "sky_fragment", &[], PassDepth::Overlay);
        let instance_layout = wgpu::VertexBufferLayout {
            array_stride: size_of::<EntityInstance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![5 => Float32x3, 6 => Float32x3, 7 => Uint32x4, 8 => Float32, 9 => Uint32, 10 => Float32x2, 11 => Float32x2, 12 => Uint32],
        };
        let entity_layout = [vertex_layout[0].clone(), instance_layout];
        let entity_pipeline = pipeline(
            "entity_vertex",
            "entity_fragment",
            &entity_layout,
            PassDepth::Write,
        );
        let entity_cube = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("shared entity cube"),
            contents: bytemuck::cast_slice(&entity_cube()),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let bin_layout = [
            vertex_layout[0].clone(),
            wgpu::VertexBufferLayout {
                array_stride: size_of::<BinInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![5 => Float32x3, 6 => Float32x2, 7 => Uint32, 8 => Uint32x2],
            },
        ];
        let bin_pipeline = pipeline(
            "bin_vertex",
            "terrain_fragment",
            &bin_layout,
            PassDepth::Write,
        );
        let mut model = bin_model();
        let bin_vertices = model.len() as u32;
        model.extend_from_slice(wooden_box_model());
        for quad in model.chunks_exact_mut(6) {
            let a = Vec3::from(quad[0].position);
            let b = Vec3::from(quad[1].position);
            let c = Vec3::from(quad[2].position);
            let normal = (b - a)
                .cross(c - a)
                .normalize()
                .round()
                .as_ivec3()
                .to_array();
            let index = light::MODEL_FACES
                .iter()
                .position(|&face| face == normal)
                .expect("container model faces are axis aligned");
            for vertex in quad {
                vertex.light_levels |= index as u32;
            }
        }
        let box_vertices = model.len() as u32;
        let bin_geometry = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("shared output bin and lid"),
            contents: bytemuck::cast_slice(&model),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let translucent = pipeline(
            "terrain_vertex",
            "terrain_fragment",
            &vertex_layout,
            PassDepth::ReadOnly,
        );
        let precipitation_layout = [wgpu::VertexBufferLayout {
            array_stride: size_of::<[f32; 4]>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![0 => Float32x4],
        }];
        let precipitation = pipeline(
            "precipitation_vertex",
            "precipitation_fragment",
            &precipitation_layout,
            PassDepth::ReadOnlyDoubleSided,
        );
        let vapor_layout = [wgpu::VertexBufferLayout {
            array_stride: size_of::<VaporInstance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
        }];
        let vapor = pipeline(
            "vapor_vertex",
            "vapor_fragment",
            &vapor_layout,
            PassDepth::ReadOnlyDoubleSided,
        );
        let crosshair = pipeline(
            "crosshair_vertex",
            "crosshair_fragment",
            &[],
            PassDepth::Overlay,
        );
        let outline = pipeline(
            "outline_vertex",
            "outline_fragment",
            &[],
            PassDepth::Outline,
        );
        let hud = pipeline(
            "hud_vertex",
            "hud_fragment",
            &hud_layout,
            PassDepth::Overlay,
        );
        let hands = pipeline(
            "hand_vertex",
            "hand_fragment",
            &hand_layout,
            PassDepth::WriteDoubleSided,
        );
        let avatar = pipeline(
            "avatar_vertex",
            "hand_fragment",
            &hand_layout,
            PassDepth::WriteDoubleSided,
        );
        let info = adapter.get_info();
        println!(
            "Graphics: {} ({:?}), {:?}",
            info.name, info.backend, config.present_mode
        );
        Ok(Self {
            instance,
            surface,
            window,
            device,
            queue,
            config,
            depth,
            terrain,
            sky,
            entity_pipeline,
            entity_cube,
            bin_pipeline,
            bin_geometry,
            bin_vertices,
            box_vertices,
            translucent,
            precipitation,
            vapor,
            vapor_buffer: DynamicBuffer::default(),
            precipitation_buffer: DynamicBuffer::default(),
            precipitation_columns: Vec::new(),
            precipitation_sample: None,
            crosshair,
            outline,
            hud,
            hands,
            avatar,
            hud_buffer: DynamicBuffer::default(),
            hand_buffer: DynamicBuffer::default(),
            avatar_buffer: DynamicBuffer::default(),
            drop_buffer: DynamicBuffer::default(),
            bin_buffer: DynamicBuffer::default(),
            bin_instances: Vec::new(),
            box_instances: Vec::new(),
            moving_lids: 0,
            blend_batch: BlendedBatch::default(),
            blend_revision: 0,
            blended_faces: 0,
            view,
            binding,
            tiles,
            glyphs,
            glyph_upload,
            held_items,
            mounted_items,
            material_revision: 0,
            surface_animations: Vec::new(),
            sections: BTreeMap::new(),
            section_bytes: 0,
            render_radius: DEFAULT_RADIUS,
            visible_sections: 0,
            daylight: light::daylight(0),
            flat_lighting: false,
            animation_tick: (0, 0.0),
            weather: Weather::CLEAR,
            minimized: size.width == 0 || size.height == 0,
            recovering_surface: false,
            capture_supported,
            measure_present: false,
            present_timing: PresentTiming::default(),
            missed_surfaces: (0, 0),
            gpu_profile,
            frame_work: FrameWork::default(),
            section_traffic: (0, 0),
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) -> bool {
        let minimized = width == 0 || height == 0;
        let visibility_changed = self.minimized != minimized;
        self.minimized = minimized;
        if minimized || (width, height) == self.size() {
            return visibility_changed;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.depth = depth_texture(&self.device, width, height);
        self.recovering_surface = false;
        true
    }

    pub fn upload(
        &mut self,
        section: SectionPosition,
        vertices: Vec<Vertex>,
        light: Vec<LightLevel>,
    ) {
        if vertices.is_empty() {
            self.unload_section(section);
            return;
        }
        let (solid, blended): (Vec<_>, Vec<_>) = if vertices
            .iter()
            .any(|vertex| materials::is_blended_layer(vertex.layer))
        {
            vertices
                .into_iter()
                .partition(|vertex| !materials::is_blended_layer(vertex.layer))
        } else {
            (vertices, Vec::new())
        };
        let upload = |data: &[Vertex]| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("section geometry"),
                    contents: bytemuck::cast_slice(data),
                    usage: wgpu::BufferUsages::VERTEX,
                })
        };
        let solid = (!solid.is_empty()).then(|| (upload(&solid), solid.len() as u32));
        let blended = (!blended.is_empty()).then(|| {
            let centers = blended
                .chunks_exact(6)
                .map(|face| {
                    face.iter().fold(Vec3::ZERO, |sum, vertex| {
                        sum + Vec3::from_slice(&vertex.position)
                    }) / 6.0
                })
                .collect();
            self.blend_revision += 1;
            BlendedSection {
                revision: self.blend_revision,
                vertices: blended,
                centers,
            }
        });
        if self.measure_present
            && let Some((_, vertices)) = &solid
        {
            self.section_traffic.0 += 1;
            self.section_traffic.1 += u64::from(*vertices) * size_of::<Vertex>() as u64;
        }
        let geometry = SectionGeometry {
            solid,
            blended,
            light,
        };
        self.section_bytes += geometry.bytes();
        if let Some(previous) = self.sections.insert(section, geometry) {
            self.section_bytes -= previous.bytes();
        }
    }

    fn light_at(
        sections: &BTreeMap<SectionPosition, SectionGeometry>,
        position: BlockPosition,
    ) -> Option<LightLevel> {
        let (page, index) = position.split();
        sections.get(&page)?.light.get(index.offset()).copied()
    }

    pub fn point_light(&self, point: [f32; 3]) -> LightLevel {
        let at = BlockPosition(point.map(|axis| axis.floor() as i32));
        Self::light_at(&self.sections, at).unwrap_or(LightLevel::SKY)
    }

    pub fn hand_light(&self, eye: [f32; 3]) -> f32 {
        let level = self.point_light(eye);
        let brightness = |n: u8| {
            let level = f32::from(n) / 15.0;
            level / (4.0 - 3.0 * level)
        };
        (0.06 + 0.94 * self.daylight * brightness(level.sky()) + 0.83 * brightness(level.block()))
            .min(1.0)
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }
    pub fn has_geometry(&self) -> bool {
        !self.sections.is_empty() || !self.bin_instances.is_empty()
    }

    pub fn clear_world(&mut self) {
        self.sections.clear();
        self.section_bytes = 0;
        self.drop_buffer = DynamicBuffer::default();
        self.bin_buffer = DynamicBuffer::default();
        self.bin_instances = Vec::new();
        self.moving_lids = 0;
        self.blend_batch = BlendedBatch::default();
        self.blend_revision = 0;
        self.blended_faces = 0;
        self.animation_tick = (0, 0.0);
    }

    pub fn unload_section(&mut self, section: SectionPosition) {
        if let Some(geometry) = self.sections.remove(&section) {
            self.section_bytes -= geometry.bytes();
        }
    }

    pub fn set_render_radius(&mut self, radius: u32) {
        self.render_radius = radius;
    }

    pub fn set_flat_lighting(&mut self, flat: bool) {
        self.flat_lighting = flat;
    }

    pub fn blended_faces(&self) -> usize {
        self.blended_faces
    }

    pub fn bin_stats(&self) -> (usize, usize, usize) {
        (
            self.bin_instances.len(),
            self.moving_lids,
            std::mem::size_of_val(self.bin_instances.as_slice()),
        )
    }

    pub fn measure_present(&mut self) {
        self.measure_present = true;
    }

    pub fn present_timing(&self) -> PresentTiming {
        self.present_timing
    }

    pub fn frame_work(&self) -> FrameWork {
        self.frame_work
    }

    pub fn collect_gpu(&mut self, profile: &mut profile::Profile) -> std::io::Result<()> {
        if let Some(gpu) = &mut self.gpu_profile {
            gpu.collect(&self.device, |stamp, micros| profile.gpu(stamp, micros))?;
        }
        Ok(())
    }

    pub fn view_stats(&self) -> (usize, usize, u64) {
        (
            self.sections.len(),
            self.visible_sections,
            self.section_bytes,
        )
    }

    pub fn set_world_tick(&mut self, tick: u64, fraction: f32) {
        self.daylight = light::daylight(tick);
        self.animation_tick = (tick, fraction);
        for (layers, animation, last) in &mut self.surface_animations {
            let (index, frame) = animation.at(tick);
            if *last != Some(index) {
                *last = Some(index);
                for &tile in layers.iter() {
                    upload_tile(&self.queue, &self.tiles, tile, frame);
                }
            }
        }
    }

    pub fn set_weather(&mut self, weather: Weather) {
        self.weather = weather;
    }

    pub fn reload_material_json(&mut self, source: &[u8]) -> GraphicResult<()> {
        let pixels = materials::parse_pixels(source)?;
        self.replace_materials(&pixels, &materials::default_large_icons());
        Ok(())
    }

    pub fn apply_pack(&mut self, pack: PackPixels) {
        self.replace_materials(&pack.pixels, &pack.large_icons);
        self.surface_animations = pack
            .surface_animations
            .into_iter()
            .map(|(layers, animation)| (layers, animation, None))
            .collect();
    }

    pub fn material_revision(&self) -> u64 {
        self.material_revision
    }

    pub fn set_imported_skin(&self, skin: PlayerSkin, pixels: &[u8]) {
        debug_assert!(matches!(skin, PlayerSkin::Steve | PlayerSkin::Local));
        debug_assert_eq!(pixels.len(), PLAYER_SKIN_TILES as usize * TILE_BYTES);
        let start = skin.first_tile();
        for (offset, pixels) in pixels.chunks_exact(TILE_BYTES).enumerate() {
            upload_tile(&self.queue, &self.tiles, start + offset as u32, pixels);
        }
    }

    fn replace_materials(&mut self, pixels: &[u8], large_icons: &LargeIcons) {
        upload_tiles(&self.queue, &self.tiles, pixels, large_icons);
        self.held_items = HeldItemMeshes::from_pixels(pixels, large_icons);
        self.mounted_items = Arc::new(MountedItemMeshes::from_pixels(pixels, large_icons));
        self.surface_animations.clear();
        self.material_revision = self.material_revision.saturating_add(1);
    }

    pub(crate) fn held_item_meshes(&self) -> &HeldItemMeshes {
        &self.held_items
    }

    pub(crate) fn mounted_items_meshes(&self) -> Arc<MountedItemMeshes> {
        Arc::clone(&self.mounted_items)
    }

    pub fn draw_menu(&mut self, hud_vertices: &[HudVertex]) -> GraphicResult<bool> {
        self.draw_frame(
            None,
            false,
            0.0,
            None,
            None,
            hud_vertices,
            &[],
            &[],
            &[],
            &[],
            &[],
            None,
            false,
            None,
        )
    }

    pub fn draw(
        &mut self,
        world: &World<DenseSection>,
        player: Player,
        submerged: bool,
        sprint_fov: f32,
        selected: Option<RayHit>,
        mining: Option<(BlockPosition, u32)>,
        hud_vertices: &[HudVertex],
        hand_vertices: &[ActorVertex],
        avatar_vertices: &[ActorVertex],
        drops: &[EntityInstance],
        bins: &[OutputBin],
        vapor: &[VaporInstance],
        capture: Option<&Path>,
        crosshair: bool,
        stamp: Option<FrameStamp>,
    ) -> GraphicResult<bool> {
        self.update_precipitation(world, player, submerged);
        self.draw_frame(
            Some(player),
            submerged,
            sprint_fov,
            selected,
            mining,
            hud_vertices,
            hand_vertices,
            avatar_vertices,
            drops,
            bins,
            vapor,
            capture,
            crosshair,
            stamp,
        )
    }

    fn update_precipitation(
        &mut self,
        world: &World<DenseSection>,
        player: Player,
        submerged: bool,
    ) {
        if submerged || !matches!(self.weather.kind, WeatherKind::Rain | WeatherKind::Snow) {
            self.precipitation_columns.clear();
            self.precipitation_sample = None;
            return;
        }
        let center = player.eye().map(|axis| axis.floor() as i32);
        let key = (center, self.animation_tick.0 / 5);
        if self.precipitation_sample == Some(key) {
            return;
        }
        self.precipitation_sample = Some(key);
        self.precipitation_columns.clear();
        let [cx, cy, cz] = center;
        for dz in -8_i32..=8 {
            for dx in -8_i32..=8 {
                if dx * dx + dz * dz > 64 {
                    continue;
                }
                let x = cx + dx;
                let z = cz + dz;
                let floor = precipitation_floor(world, x, z, cy - 8);
                let top = cy + 8;
                if floor < top {
                    self.precipitation_columns.push([
                        x as f32 + 0.5,
                        floor as f32,
                        z as f32 + 0.5,
                        top as f32,
                    ]);
                }
            }
        }
    }

    fn draw_frame(
        &mut self,
        player: Option<Player>,
        submerged: bool,
        sprint_fov: f32,
        selected: Option<RayHit>,
        mining: Option<(BlockPosition, u32)>,
        hud_vertices: &[HudVertex],
        hand_vertices: &[ActorVertex],
        avatar_vertices: &[ActorVertex],
        drops: &[EntityInstance],
        bins: &[OutputBin],
        vapor: &[VaporInstance],
        capture: Option<&Path>,
        crosshair: bool,
        stamp: Option<FrameStamp>,
    ) -> GraphicResult<bool> {
        if self.minimized {
            return Ok(false);
        }
        if !hud_vertices.is_empty() {
            font::upload(&self.queue, &self.glyphs, &mut self.glyph_upload);
        }
        if capture.is_some() && !self.config.usage.contains(wgpu::TextureUsages::COPY_SRC) {
            if !self.capture_supported {
                return Err("this display surface cannot capture rendered frames".into());
            }
            self.config.usage |= wgpu::TextureUsages::COPY_SRC;
            self.surface.configure(&self.device, &self.config);
        }
        let acquire_start = self.measure_present.then(Instant::now);
        let texture = self.surface.get_current_texture();
        let acquire_us = acquire_start.map_or(0, |start| start.elapsed().as_micros() as u64);
        if self.measure_present && !matches!(&texture, CurrentSurfaceTexture::Success(_)) {
            self.missed_surfaces.0 += 1;
            self.missed_surfaces.1 += acquire_us;
        }
        let suboptimal = matches!(&texture, CurrentSurfaceTexture::Suboptimal(_));
        let frame = match texture {
            CurrentSurfaceTexture::Success(frame) | CurrentSurfaceTexture::Suboptimal(frame) => {
                frame
            }
            CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                return Ok(false);
            }
            CurrentSurfaceTexture::Lost => {
                self.surface = self.instance.create_surface(self.window.clone())?;
                self.surface.configure(&self.device, &self.config);
                return Ok(false);
            }
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => return Ok(false),
            CurrentSurfaceTexture::Validation => {
                let size = self.window.inner_size();
                if (size.width, size.height) != self.size() {
                    self.resize(size.width, size.height);
                    return Ok(false);
                }
                if self.recovering_surface {
                    return Err("render surface validation failed after recovery".into());
                }
                self.recovering_surface = true;
                self.surface = self.instance.create_surface(self.window.clone())?;
                self.surface.configure(&self.device, &self.config);
                return Ok(false);
            }
        };
        self.recovering_surface = false;
        if (frame.texture.width(), frame.texture.height()) != self.size() {
            drop(frame);
            let size = self.window.inner_size();
            if !self.resize(size.width, size.height) && !self.minimized {
                self.surface.configure(&self.device, &self.config);
            }
            return Ok(false);
        }
        let prepare_start = self.measure_present.then(Instant::now);
        let gpu_sample =
            stamp.and_then(|stamp| Some((self.gpu_profile.as_mut()?.reserve()?, stamp)));
        let width = self.config.width as f32;
        let height = self.config.height as f32;
        let (projection_view, sky_direction) =
            player.map_or((Mat4::IDENTITY, Mat4::IDENTITY), |player| {
                let eye = Vec3::from_slice(&player.eye());
                let direction = Vec3::from_slice(&player.direction());
                let far = (24.0 * (self.render_radius + 1) as f32).max(256.0);
                let projection = Mat4::perspective_rh(
                    (67.0 + sprint_fov).to_radians(),
                    width / height,
                    0.06,
                    far,
                );
                (
                    projection * Mat4::look_at_rh(eye, eye + direction, Vec3::Y),
                    (projection * Mat4::look_at_rh(Vec3::ZERO, direction, Vec3::Y)).inverse(),
                )
            });
        let [selection_min, selection_max] = selected.map_or([[0.0; 4]; 2], |hit| {
            let coordinates = hit.block.0.map(|coordinate| coordinate as f32);
            hit.selection.map(|bounds| {
                let [x, y, z] = std::array::from_fn(|axis| coordinates[axis] + bounds[axis]);
                [x, y, z, 0.0]
            })
        });
        let daylight = if player.is_some() { self.daylight } else { 1.0 };
        let cloud_cover = player.map_or(0.0, |_| self.weather.cloud_cover);
        let daylight_color = f64::from(daylight);
        let clouds = f64::from(cloud_cover);
        let (tick, fraction) = self.animation_tick;
        let fog = DistanceFog::new(player.map_or([0.0; 3], Player::eye), self.render_radius);
        let [x, y, z] = fog.eye;
        let uniforms = View {
            projection_view: projection_view.to_cols_array_2d(),
            sky_direction: sky_direction.to_cols_array_2d(),
            selection_min,
            selection_max,
            viewport: [
                2.0 / width,
                2.0 / height,
                match self.weather.season {
                    None => 0.0,
                    Some(Season::Spring) => 1.0,
                    Some(Season::Summer) => 2.0,
                    Some(Season::Autumn) => 3.0,
                    Some(Season::Winter) => 4.0,
                },
                match self.weather.kind {
                    WeatherKind::Rain => 1.0,
                    WeatherKind::Snow => 2.0,
                    _ => 0.0,
                },
            ],
            lighting: [
                daylight,
                cloud_cover,
                fraction * 0.1,
                if capture.is_some() { 0.0 } else { fraction },
            ],
            clock: [
                (tick % WORLD_DAY_TICKS) as f32 / WORLD_DAY_TICKS as f32,
                fog.start,
                f32::from(self.flat_lighting),
                f32::from(submerged),
            ],
            fog_camera: [x, y, z, fog.end],
            mining: mining.map_or([0.0; 4], |(position, stage)| {
                let [x, y, z] = position.0.map(|axis| axis as f32);
                [x, y, z, (materials::CRACK_START + stage) as f32]
            }),
        };
        self.queue
            .write_buffer(&self.view, 0, bytemuck::bytes_of(&uniforms));
        let color = frame.texture.create_view(&Default::default());
        let hud = self
            .hud_buffer
            .write(&self.device, &self.queue, hud_vertices);
        let hands = self
            .hand_buffer
            .write(&self.device, &self.queue, hand_vertices);
        let avatar = self
            .avatar_buffer
            .write(&self.device, &self.queue, avatar_vertices);
        let drops = self.drop_buffer.write(&self.device, &self.queue, drops);
        let vapor = self.vapor_buffer.write(&self.device, &self.queue, vapor);
        let precipitation = player.and_then(|_| {
            self.precipitation_buffer
                .write(&self.device, &self.queue, &self.precipitation_columns)
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let interest = player.map(|player| Interest::around(player, self.render_radius));
        let frustum = Frustum::new(projection_view);
        self.bin_instances.clear();
        self.box_instances.clear();
        self.moving_lids = 0;
        let lid_tick = if capture.is_some() {
            tick
        } else {
            tick.saturating_sub(1)
        };
        if let Some(interest) = interest {
            for bin in bins {
                if bin.is_grain_cabinet()
                    || bin.is_cellar_shelf()
                    || bin.is_large_grain_jar()
                    || bin.is_kitchen_drawer()
                    || !interest.includes(bin.position.split().0)
                {
                    continue;
                }
                let origin = bin.position.0.map(|v| v as f32);
                let [x, y, z] = origin;
                if frustum.includes_bounds([x - 0.2, y, z - 0.2], [x + 1.2, y + 2.0, z + 1.2]) {
                    let progress = bin.lid_progress(lid_tick);
                    self.moving_lids += usize::from(progress[0] != progress[1]);
                    let instances = if bin.is_wooden_box() {
                        &mut self.box_instances
                    } else {
                        &mut self.bin_instances
                    };
                    instances.push(BinInstance {
                        origin,
                        progress,
                        facing: bin.facing as u32,
                        light: {
                            let (page, _) = bin.position.split();
                            let local = self.sections.get(&page);
                            light::model_face_lights(bin.position, |position| {
                                let (section, index) = position.split();
                                let geometry = if section == page {
                                    local
                                } else {
                                    self.sections.get(&section)
                                }?;
                                geometry.light.get(index.offset()).copied()
                            })
                        },
                    });
                }
            }
        }
        let chest_count = self.bin_instances.len() as u32;
        self.bin_instances.append(&mut self.box_instances);
        let bins = self
            .bin_buffer
            .write(&self.device, &self.queue, &self.bin_instances);
        let cull_start = self.measure_present.then(Instant::now);
        let visible: Vec<_> = self
            .sections
            .iter()
            .filter_map(|(&position, geometry)| {
                (interest.is_some_and(|view| view.includes(position))
                    && fog.includes(position)
                    && frustum.includes(position))
                .then_some((position, geometry))
            })
            .collect();
        self.visible_sections = visible.len();
        let cull_us = profile::elapsed_us(cull_start);
        let blend_start = self.measure_present.then(Instant::now);
        let blend = player.and_then(|player| {
            self.blend_batch.prepare(
                &self.device,
                &self.queue,
                player,
                visible.iter().filter_map(|(position, section)| {
                    section.blended.as_ref().map(|mesh| (*position, mesh))
                }),
            )
        });
        self.blended_faces = blend.map_or(0, |(_, _, count)| count as usize / 6);
        let blend_us = profile::elapsed_us(blend_start);
        let mut work = FrameWork::default();
        if self.measure_present {
            let mut draw = |vertices: u32, instances: u32| {
                work.draws += 1;
                work.triangles += u64::from(vertices / 3) * u64::from(instances);
            };
            if player.is_some() {
                draw(3, 1);
                for (_, count) in visible
                    .iter()
                    .filter_map(|(_, section)| section.solid.as_ref())
                {
                    draw(*count, 1);
                }
                if let Some((_, count)) = bins {
                    if chest_count != 0 {
                        draw(self.bin_vertices, chest_count);
                    }
                    if chest_count < count {
                        draw(self.box_vertices - self.bin_vertices, count - chest_count);
                    }
                }
                for (batch, vertices) in [(drops, 36), (vapor, 6), (precipitation, 6)] {
                    if let Some((_, count)) = batch {
                        draw(vertices, count);
                    }
                }
                if let Some((_, count)) = avatar {
                    draw(count, 1);
                }
                if let Some((_, _, count)) = blend {
                    draw(count, 1);
                }
                if selected.is_some() {
                    draw(72, 1);
                }
                work.instances = [bins, drops, vapor, precipitation]
                    .into_iter()
                    .flatten()
                    .map(|(_, count)| u64::from(count))
                    .sum();
            }
            // Hands and HUD each issue one draw, even when sharing a render pass.
            work.draws += u64::from(hands.is_some()) + u64::from(hud.is_some());
            work.triangles += [hands, hud]
                .into_iter()
                .flatten()
                .map(|(_, count)| u64::from(count / 3))
                .sum::<u64>();
            if crosshair && capture.is_none() {
                work.draws += 1;
                work.triangles += 4;
            }
        }
        let prepare_us = profile::elapsed_us(prepare_start);
        let encode_start = self.measure_present.then(Instant::now);
        let timestamps = self.gpu_profile.as_ref().filter(|_| gpu_sample.is_some());
        let draw_overlay = |pass: &mut wgpu::RenderPass<'_>| {
            if let Some((buffer, count)) = hud {
                pass.set_pipeline(&self.hud);
                pass.set_vertex_buffer(0, buffer.slice(..));
                pass.draw(0..count, 0..1);
            }
            if crosshair && capture.is_none() {
                pass.set_pipeline(&self.crosshair);
                pass.draw(0..12, 0..1);
            }
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.015 + (0.165 - 0.022 * clouds) * daylight_color,
                            g: 0.025 + (0.305 - 0.118 * clouds) * daylight_color,
                            b: 0.06 + (0.32 - 0.105 * clouds) * daylight_color,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    stencil_ops: None,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                }),
                timestamp_writes: timestamps.map(|gpu| gpu.timestamps(true, hands.is_none())),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.binding, &[]);
            if player.is_some() {
                pass.set_pipeline(&self.sky);
                pass.draw(0..3, 0..1);
                pass.set_pipeline(&self.terrain);
                for (buffer, count) in visible
                    .iter()
                    .filter_map(|(_, section)| section.solid.as_ref())
                {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..*count, 0..1);
                }
                if let Some((buffer, count)) = drops {
                    pass.set_pipeline(&self.entity_pipeline);
                    pass.set_vertex_buffer(0, self.entity_cube.slice(..));
                    pass.set_vertex_buffer(1, buffer.slice(..));
                    pass.draw(0..36, 0..count);
                }
                if let Some((buffer, count)) = bins {
                    pass.set_pipeline(&self.bin_pipeline);
                    pass.set_vertex_buffer(0, self.bin_geometry.slice(..));
                    pass.set_vertex_buffer(1, buffer.slice(..));
                    if chest_count != 0 {
                        pass.draw(0..self.bin_vertices, 0..chest_count);
                    }
                    if chest_count < count {
                        pass.draw(self.bin_vertices..self.box_vertices, chest_count..count);
                    }
                }
                if let Some((buffer, count)) = avatar {
                    pass.set_pipeline(&self.avatar);
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..count, 0..1);
                }

                if let Some((vertices, indices, count)) = blend {
                    pass.set_pipeline(&self.translucent);
                    pass.set_vertex_buffer(0, vertices.slice(..));
                    pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..count, 0, 0..1);
                }
                if let Some((buffer, count)) = vapor {
                    pass.set_pipeline(&self.vapor);
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..6, 0..count);
                }
                if let Some((buffer, count)) = precipitation {
                    pass.set_pipeline(&self.precipitation);
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..6, 0..count);
                }
                if selected.is_some() {
                    pass.set_pipeline(&self.outline);
                    pass.draw(0..72, 0..1);
                }
            }
            if hands.is_none() {
                draw_overlay(&mut pass);
            }
        }
        if let Some((buffer, count)) = hands {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("first-person model"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    stencil_ops: None,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                }),
                timestamp_writes: timestamps.map(|gpu| gpu.timestamps(false, true)),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.binding, &[]);
            pass.set_pipeline(&self.hands);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..count, 0..1);
            draw_overlay(&mut pass);
        }
        let readback = capture
            .map(|_| self.copy_frame(&mut encoder, &frame.texture))
            .transpose()?;
        if let Some((gpu, (slot, stamp))) = timestamps.zip(gpu_sample) {
            gpu.resolve(&mut encoder, slot, stamp);
        }
        let command = encoder.finish();
        let encode_us = profile::elapsed_us(encode_start);
        let submit_start = self.measure_present.then(Instant::now);
        let submitted = self.queue.submit([command]);
        self.window.pre_present_notify();
        frame.present();
        if let Some(start) = submit_start {
            let (surface_misses, failed_acquire_us) = std::mem::take(&mut self.missed_surfaces);
            self.present_timing = PresentTiming {
                acquire_us,
                submit_present_us: start.elapsed().as_micros() as u64,
                surface_misses,
                failed_acquire_us,
                prepare_us,
                cull_us,
                blend_us,
                encode_us,
            };
            (work.buffer_creates, work.section_upload_bytes) =
                std::mem::take(&mut self.section_traffic);
            work.blend_upload_bytes =
                self.blend_batch.vertex_buffer.traffic.1 + self.blend_batch.index_buffer.traffic.1;
            work.vertex_upload_bytes = work.section_upload_bytes;
            for buffer in [
                &mut self.hud_buffer,
                &mut self.hand_buffer,
                &mut self.avatar_buffer,
                &mut self.drop_buffer,
                &mut self.vapor_buffer,
                &mut self.precipitation_buffer,
                &mut self.bin_buffer,
                &mut self.blend_batch.vertex_buffer,
                &mut self.blend_batch.index_buffer,
            ] {
                let (creates, bytes) = std::mem::take(&mut buffer.traffic);
                work.buffer_creates += creates;
                work.vertex_upload_bytes += bytes;
            }
            self.frame_work = work;
        }
        if let Some((path, (buffer, stride))) = capture.zip(readback) {
            self.save_frame(path, &buffer, stride, submitted)?;
        }
        if suboptimal {
            self.surface.configure(&self.device, &self.config);
        }
        Ok(true)
    }

    fn copy_frame(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::Texture,
    ) -> GraphicResult<(wgpu::Buffer, u32)> {
        let [width, height] = [self.config.width, self.config.height];
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let stride = (width * 4).div_ceil(align) * align;
        let size = u64::from(stride) * u64::from(height);
        if size > 64 * 1024 * 1024 {
            return Err("capture exceeds the 64 MiB readback limit".into());
        }
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("reference frame"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            source.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        Ok((buffer, stride))
    }

    fn save_frame(
        &self,
        path: &Path,
        buffer: &wgpu::Buffer,
        stride: u32,
        submitted: wgpu::SubmissionIndex,
    ) -> GraphicResult<()> {
        let bgra = match self.config.format {
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => true,
            wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb => false,
            _ => return Err("capture needs an 8-bit RGBA or BGRA display surface".into()),
        };
        let (ready, mapped) = mpsc::sync_channel(1);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = ready.send(result);
        });
        self.device.poll(wgpu::PollType::Wait {
            submission_index: Some(submitted),
            timeout: Some(Duration::from_secs(10)),
        })?;
        mapped.recv_timeout(Duration::from_secs(1))??;
        let data = slice.get_mapped_range();
        let width_bytes = self.config.width as usize * 4;
        let mut pixels = Vec::with_capacity(width_bytes * self.config.height as usize);
        for row in data.chunks_exact(stride as usize) {
            pixels.extend_from_slice(&row[..width_bytes]);
        }
        drop(data);
        buffer.unmap();
        if bgra {
            for pixel in pixels.chunks_exact_mut(4) {
                pixel.swap(0, 2);
            }
        }
        let file = OpenOptions::new().write(true).create_new(true).open(path)?;
        let mut encoder = png::Encoder::new(file, self.config.width, self.config.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header()?.write_image_data(&pixels)?;
        Ok(())
    }
}

fn upload_tiles(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    pixels: &[u8],
    large_icons: &LargeIcons,
) {
    debug_assert_eq!(pixels.len(), TILE_LAYERS as usize * TILE_BYTES);
    for (tile, image) in pixels.chunks_exact(TILE_BYTES).enumerate() {
        let tile = tile as u32;
        upload_tile(
            queue,
            texture,
            tile,
            materials::large_icon_or(large_icons, tile, image),
        );
    }
}

fn expand_tile(source: &[u8]) -> [u8; LARGE_ICON_BYTES] {
    debug_assert_eq!(source.len(), TILE_BYTES);
    let mut output = [0; LARGE_ICON_BYTES];
    let scale = LARGE_ICON_EDGE as usize / TILE_EDGE as usize;
    for (y, row) in output
        .chunks_exact_mut(LARGE_ICON_EDGE as usize * 4)
        .enumerate()
    {
        let start = (y / scale) * TILE_EDGE as usize * 4;
        let source_row = &source[start..start + TILE_EDGE as usize * 4];
        for (x, rgba) in row.chunks_exact_mut(4).enumerate() {
            let start = (x / scale) * 4;
            rgba.copy_from_slice(&source_row[start..start + 4]);
        }
    }
    output
}

fn upload_tile(queue: &wgpu::Queue, texture: &wgpu::Texture, tile: u32, pixels: &[u8]) {
    let expanded;
    let pixels = if pixels.len() == TILE_BYTES {
        expanded = expand_tile(pixels);
        expanded.as_slice()
    } else {
        debug_assert_eq!(pixels.len(), LARGE_ICON_BYTES);
        pixels
    };
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: (tile % TILES_PER_SLICE) * LARGE_ICON_EDGE,
                y: 0,
                z: tile / TILES_PER_SLICE,
            },
            aspect: wgpu::TextureAspect::All,
        },
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(LARGE_ICON_EDGE * 4),
            rows_per_image: Some(LARGE_ICON_EDGE),
        },
        wgpu::Extent3d {
            width: LARGE_ICON_EDGE,
            height: LARGE_ICON_EDGE,
            depth_or_array_layers: 1,
        },
    );
}

#[derive(Default)]
struct DynamicBuffer {
    buffer: Option<wgpu::Buffer>,
    capacity: u64,
    traffic: (u64, u64),
}

impl DynamicBuffer {
    fn write<T: Pod>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vertices: &[T],
    ) -> Option<(&wgpu::Buffer, u32)> {
        self.upload(device, queue, vertices, wgpu::BufferUsages::VERTEX)
    }

    fn upload<T: Pod>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vertices: &[T],
        usage: wgpu::BufferUsages,
    ) -> Option<(&wgpu::Buffer, u32)> {
        if vertices.is_empty() {
            return None;
        }
        let data = bytemuck::cast_slice(vertices);
        let length = data.len() as u64;
        if self.capacity < length {
            self.traffic.0 += 1;
            self.capacity = length.next_power_of_two();
            self.buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("dynamic geometry"),
                size: self.capacity,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        let buffer = self.buffer.as_ref().expect("vertex storage was allocated");
        queue.write_buffer(buffer, 0, data);
        self.traffic.1 = self.traffic.1.saturating_add(length);
        Some((buffer, vertices.len() as u32))
    }
}

fn depth_texture(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

#[cfg(test)]
#[test]
fn translucent_indices_match_stable_depth_order_after_turning() {
    let centers = [
        Vec3::new(1.0, 0.0, 4.0),
        Vec3::new(2.0, 0.0, -2.0),
        Vec3::new(0.0, 3.0, 4.0),
        Vec3::new(3.0, 0.0, 4.0),
    ];
    let eye = Vec3::new(-5.0, 1.0, 1.0);
    let mut order = Vec::new();
    let mut indices = Vec::new();
    for axis in [Vec3::Z, -Vec3::Z, Vec3::X, Vec3::Z] {
        let mut expected = Vec::from_iter(0..centers.len());
        expected.sort_by(|&left, &right| {
            ((centers[right] - eye).dot(axis)).total_cmp(&((centers[left] - eye).dot(axis)))
        });
        let expected: Vec<_> = expected
            .into_iter()
            .flat_map(|face| face as u32 * 6..(face as u32 + 1) * 6)
            .collect();
        sort_blended_faces(&centers, eye, axis, &mut order, &mut indices);
        assert_eq!(indices, expected);
    }
}
