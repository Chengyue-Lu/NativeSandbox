struct View {
    projection_view: mat4x4<f32>,
    sky_direction: mat4x4<f32>,
    selection_min: vec4<f32>,
    selection_max: vec4<f32>,
    viewport: vec4<f32>,
    lighting: vec4<f32>,
    clock: vec4<f32>, // day fraction, start of distance fog, flat lighting, submerged camera
    fog_camera: vec4<f32>, // camera position and end of distance fog
    mining: vec4<f32>, // target block position and crack tile
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var tiles: texture_2d_array<f32>;
@group(0) @binding(2) var tile_sampler: sampler;
@group(0) @binding(3) var glyphs: texture_2d<f32>;

fn water_fog() -> vec3<f32> {
    return vec3<f32>(0.023, 0.122, 0.208) * (0.38 + 0.62 * view.lighting.x);
}

struct SkyFragment {
    @builtin(position) position: vec4<f32>,
    @location(0) ray: vec3<f32>,
}

@vertex
fn sky_vertex(@builtin(vertex_index) index: u32) -> SkyFragment {
    let points = array<vec2<f32>, 3>(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    let point = points[index];
    let ray = view.sky_direction * vec4(point, 1.0, 1.0);
    return SkyFragment(vec4(point, 1.0, 1.0), ray.xyz);
}

fn sky_color(ray: vec3<f32>) -> vec3<f32> {
    if view.clock.w > 0.0 {
        let light_from_surface = 0.68 + 0.48 * smoothstep(-0.2, 0.78, ray.y);
        return water_fog() * light_from_surface;
    }
    let angle = view.clock.x * 6.2831853;
    let sun = normalize(vec3(sin(angle), cos(angle), -0.22));
    let day = smoothstep(-0.22, 0.30, sun.y);
    let high = pow(max(0.0, ray.y), 0.52);
    let clouds = view.lighting.y;
    let twilight = 1.0 - smoothstep(0.02, 0.38, abs(sun.y));
    let on_sun_side = max(dot(ray, sun), 0.0);
    let horizon = mix(vec3(0.026, 0.039, 0.082), vec3(0.49, 0.72, 0.86), day);
    let zenith = mix(vec3(0.005, 0.010, 0.027), vec3(0.088, 0.285, 0.59), day);
    var color = mix(horizon, zenith, high);
    color += vec3(0.49, 0.13, 0.035) * (1.0 - high) * twilight * (0.28 + 0.72 * on_sun_side);
    let overcast = vec3(0.29, 0.36, 0.43) * (0.20 + 0.80 * day)
        + vec3(0.05, 0.07, 0.09) * day;
    color = mix(color, overcast, clouds * 0.67);
    let azimuth = atan2(ray.x, ray.z) / 6.2831853;
    let band = asin(clamp(ray.y, -1.0, 1.0)) / 3.1415927;
    let star_uv = vec2(azimuth * 190.0, band * 112.0);
    let star = fract(sin(dot(floor(star_uv), vec2(31.685, 87.237))) * 18273.723);
    let point = 1.0 - smoothstep(0.045, 0.14, length(fract(star_uv) - 0.5));
    color += vec3(0.74, 0.80, 0.96) * point * step(0.978, star) * (1.0 - day)
        * (1.0 - clouds) * smoothstep(0.0, 0.22, ray.y);
    let sun_disc = smoothstep(0.9981, 0.9991, dot(ray, sun)) * smoothstep(-0.06, 0.01, sun.y);
    let moon_disc = smoothstep(0.9982, 0.9992, dot(ray, -sun)) * smoothstep(-0.04, 0.06, -sun.y);
    color += (vec3(1.0, 0.79, 0.39) * sun_disc + vec3(0.44, 0.55, 0.79) * moon_disc) * (1.0 - clouds * 0.80);
    return color;
}

@fragment
fn sky_fragment(pixel: SkyFragment) -> @location(0) vec4<f32> {
    return vec4(sky_color(normalize(pixel.ray)), 1.0);
}

struct Fragment {
    @builtin(position) clip: vec4<f32>,
    @location(1) light: f32,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) layer: u32,
    @location(4) illumination: vec2<f32>,
    @location(5) world: vec3<f32>,
    @location(6) tint: f32,
}

@vertex
fn terrain_vertex(
    @location(0) position: vec3<f32>,
    @location(1) light: f32,
    @location(2) uv: vec2<f32>,
    @location(3) layer: u32,
    @location(4) light_levels: u32,
) -> Fragment {
    let corner_levels = vec2<f32>(f32((light_levels >> 6u) & 63u), f32(light_levels & 63u)) / 60.0;
    let illumination = select(corner_levels, unpack_light(light_levels >> 12u), view.clock.z > 0.0);
    let seasonal_layer = layer | (((light_levels >> 20u) & 3u) << 30u);
    return Fragment(view.projection_view * vec4<f32>(position, 1.0), light, uv, seasonal_layer, illumination, position, 1.0);
}

fn unpack_light(levels: u32) -> vec2<f32> {
    return vec2<f32>(f32((levels >> 4u) & 15u), f32(levels & 15u)) / 15.0;
}

@vertex
fn entity_vertex(
    @location(0) position: vec3<f32>,
    @location(1) light: f32,
    @location(2) uv: vec2<f32>,
    @location(3) face: u32,
    @location(5) center: vec3<f32>,
    @location(6) extent: vec3<f32>,
    @location(7) layers: vec4<u32>,
    @location(8) phase: f32,
    @location(9) sprite: u32,
    @location(10) turn: vec2<f32>,
    @location(11) tilt: vec2<f32>,
    @location(12) light_levels: u32,
) -> Fragment {
    if sprite == 2u {
        let pv = view.projection_view;
        let right = normalize(vec3(pv[0].x, pv[1].x, pv[2].x));
        let up = normalize(vec3(pv[0].y, pv[1].y, pv[2].y));
        let world = center + (right * position.x + up * position.y) * extent.x;
        let sample_uv = turn + vec2(1.0 - uv.x, uv.y) * 0.25;
        return Fragment(pv * vec4<f32>(world, 1.0), 1.0, sample_uv, layers.x, unpack_light(layers.y), world, 0.6);
    }
    if sprite == 3u || sprite == 4u {
        let p = position * extent;
        let roll = vec3(p.x, p.y * cos(tilt.x) - p.z * sin(tilt.x), p.z * cos(tilt.x) + p.y * sin(tilt.x));
        let bend = vec3(roll.x * cos(tilt.y) - roll.y * sin(tilt.y), roll.y * cos(tilt.y) + roll.x * sin(tilt.y), roll.z);
        let world = center + vec3(bend.x * turn.x + bend.z * turn.y, bend.y, bend.z * turn.x - bend.x * turn.y);
        return Fragment(view.projection_view * vec4<f32>(world, 1.0), light, uv, layers.x + select(face, 0u, sprite == 4u), unpack_light(light_levels), world, 1.0);
    }
    let bob = select(0.0, 0.10 + 0.10 * sin(view.lighting.z + phase), phase >= 0.0);
    let z = select(position.z, 0.0, sprite != 0u);
    let point = vec3<f32>(position.x * turn.x + z * turn.y, position.y,
                          z * turn.x - position.x * turn.y);
    if sprite != 0u {
        let world = center + point * extent.x + vec3<f32>(0.0, bob * 0.55, 0.0);
        return Fragment(view.projection_view * vec4<f32>(world, 1.0), 1.0, uv, layers.x, vec2(1.0, 0.0), world, 1.0);
    }
    let world = center + point * extent.x + vec3<f32>(0.0, bob, 0.0);
    return Fragment(view.projection_view * vec4<f32>(world, 1.0), light, uv, layers[select(2u, face, face < 4u)], vec2(1.0, 0.0), world, 1.0);
}

fn container_turn(point: vec2<f32>, facing: u32) -> vec2<f32> {
    switch facing {
        case 1u: { return vec2<f32>(-point.y, point.x); }
        case 2u: { return -point; }
        case 3u: { return vec2<f32>(point.y, -point.x); }
        default: { return point; }
    }
}

fn container_light(levels: vec2<u32>, face: u32) -> vec2<f32> {
    return unpack_light(levels[face / 4u] >> (8u * (face % 4u)));
}

@vertex
fn bin_vertex(
    @location(0) position: vec3<f32>,
    @location(1) light: f32,
    @location(2) uv: vec2<f32>,
    @location(3) layer: u32,
    @location(4) flags: u32,
    @location(5) origin: vec3<f32>,
    @location(6) progress: vec2<f32>,
    @location(7) facing: u32,
    @location(8) light_levels: vec2<u32>,
) -> Fragment {
    let face_normals = array(
        vec3(1.0, 0.0, 0.0), vec3(-1.0, 0.0, 0.0),
        vec3(0.0, 1.0, 0.0), vec3(0.0, -1.0, 0.0),
        vec3(0.0, 0.0, 1.0), vec3(0.0, 0.0, -1.0),
    );
    var normal = face_normals[flags & 7u];
    var point = position;
    if (flags & 1048576u) != 0u {
        let t = mix(progress.x, progress.y, view.lighting.w);
        let remaining = 1.0 - t;
        let angle = (1.0 - remaining * remaining * remaining) * 1.5707963;
        let arm = position.yz - vec2<f32>(0.625, 0.9375);
        let c = cos(angle);
        let s = sin(angle);
        point.y = 0.625 + c * arm.x - s * arm.y;
        point.z = 0.9375 + s * arm.x + c * arm.y;
        normal = vec3(normal.x, c * normal.y - s * normal.z, s * normal.y + c * normal.z);
    }
    if (flags & 2097152u) != 0u {
        let t = mix(progress.x, progress.y, view.lighting.w);
        point.z += 0.48 * t * t * (3.0 - 2.0 * t);
    }
    let rotated = container_turn(point.xz - vec2<f32>(0.5), facing);
    point.x = rotated.x + 0.5;
    point.z = rotated.y + 0.5;
    let normal_xz = container_turn(normal.xz, facing);
    let weight = abs(vec3(normal_xz.x, normal.y, normal_xz.y));
    let illumination = (
        weight.x * container_light(light_levels, select(1u, 0u, normal_xz.x >= 0.0))
        + weight.y * container_light(light_levels, select(3u, 2u, normal.y >= 0.0))
        + weight.z * container_light(light_levels, select(5u, 4u, normal_xz.y >= 0.0))
    ) / (weight.x + weight.y + weight.z);
    let world = origin + point;
    return Fragment(view.projection_view * vec4<f32>(world, 1.0), light, uv, layer, illumination, world, 1.0);
}

fn tile_pixel(uv: vec2<f32>, tile: u32) -> vec4<f32> {
    let edge = f32(MATERIAL_TILE_EDGE);
    let texel = vec2<i32>(clamp(uv * edge, vec2<f32>(0.0), vec2<f32>(edge - 1.0)));
    let offset = vec2<i32>(i32((tile % TILES_PER_SLICE) * MATERIAL_TILE_EDGE), 0);
    return textureLoad(tiles, texel + offset, i32(tile / TILES_PER_SLICE), 0);
}

fn brightness(level: f32) -> f32 {
    return level / (4.0 - 3.0 * level);
}

struct PrecipitationFragment {
    @builtin(position) clip: vec4<f32>,
    @location(0) coordinates: vec2<f32>,
    @location(1) @interpolate(flat) distance: f32,
    @location(2) @interpolate(flat) phase: f32,
}

@vertex
fn precipitation_vertex(
    @builtin(vertex_index) index: u32,
    @location(0) column: vec4<f32>,
) -> PrecipitationFragment {
    let corners = array<vec2<f32>, 6>(
        vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0),
        vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0),
    );
    let corner = corners[index];
    let delta = column.xz - view.fog_camera.xz;
    let distance = length(delta);
    let right = vec2(delta.y, -delta.x) / max(distance, 0.001);
    let position = column.xz + right * (corner.x - 0.5) * 0.95;
    let y = mix(column.y, column.w, corner.y);
    let phase = fract(sin(dot(column.xz, vec2(13.15, 79.31))) * 14285.13);
    return PrecipitationFragment(
        view.projection_view * vec4(position.x, y, position.y, 1.0),
        vec2(corner.x, y), distance, phase,
    );
}

@fragment
fn precipitation_fragment(pixel: PrecipitationFragment) -> @location(0) vec4<f32> {
    let snow = view.viewport.w > 1.0;
    let seconds = view.clock.x * 1200.0 + view.lighting.w * 0.05;
    let fall = pixel.coordinates.y * 0.83 + seconds * select(7.5, 1.3, snow) + pixel.phase * 19.0;
    let bands = pixel.coordinates.x * 5.0 - fall * select(0.14, 0.02, snow);
    let phase = fract(sin(dot(floor(vec2(bands, fall)), vec2(10.71, 34.51))) * 1324.31);
    let x = abs(fract(bands) - (0.15 + phase * 0.70));
    let y = fract(fall);
    let drop = (1.0 - smoothstep(0.020, select(0.054, 0.16, snow), x))
        * smoothstep(0.02, 0.09, y)
        * (1.0 - smoothstep(0.12, select(0.38, 0.21, snow), y));
    let distance_fade = smoothstep(0.7, 2.7, pixel.distance) * (1.0 - smoothstep(4.5, 8.0, pixel.distance));
    let opacity = drop * distance_fade * view.lighting.y * select(0.29, 0.51, snow);
    let tint = select(vec3(0.48, 0.64, 0.78), vec3(0.79, 0.89, 0.96), snow);
    return vec4(tint * (0.45 + view.lighting.x * 0.55), opacity);
}

struct VaporPixel {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) info: vec3<f32>,
}

@vertex
fn vapor_vertex(
    @builtin(vertex_index) index: u32,
    @location(0) center: vec3<f32>,
    @location(1) particle: vec4<f32>,
) -> VaporPixel {
    let corners = array<vec2<f32>, 6>(
        vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0),
        vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(1.0, 1.0),
    );
    let uv = corners[index];
    let pv = view.projection_view;
    let right = normalize(vec3(pv[0].x, pv[1].x, pv[2].x));
    let up = normalize(vec3(pv[0].y, pv[1].y, pv[2].y));
    let point = center + (right * uv.x + up * uv.y * (0.86 + 0.55 * particle.z)) * particle.x * 0.5;
    return VaporPixel(pv * vec4(point, 1.0), uv, particle.yzw);
}

@fragment
fn vapor_fragment(pixel: VaporPixel) -> @location(0) vec4<f32> {
    let texel = floor(pixel.uv * 10.0 + 0.5) / 10.0;
    let sway = sin(pixel.info.z * 2.1) * 0.2;
    let lobe = min(
        length((texel - vec2(sway, 0.12)) * vec2(1.15, 1.20)),
        length((texel - vec2(-sway - 0.16, -0.16)) * vec2(1.40, 1.50)),
    );
    let grain = fract(sin(dot(texel + vec2(pixel.info.z), vec2(41.3, 79.5))) * 4373.7);
    let alpha = pixel.info.x * (1.0 - smoothstep(0.38, 0.93, lobe + grain * 0.16));
    let shade = mix(vec3(0.44, 0.42, 0.38), vec3(0.88, 0.94, 0.98), pixel.info.y);
    return vec4(shade * (0.36 + view.lighting.x * 0.64), alpha);
}

fn world_color(pixel: Fragment, crack_normal: vec3<f32>) -> vec4<f32> {
    let ray = pixel.world - view.fog_camera.xyz;
    let range_sq = dot(ray.xz, ray.xz);
    let fog_end = view.fog_camera.w;
    if fog_end > 0.0 && range_sq >= fog_end * fog_end {
        discard;
    }
    let texel = tile_pixel(pixel.uv, pixel.layer & 1073741823u);
    if texel.a == 0.0 {
        discard;
    }
    let sky_tint = mix(vec3<f32>(1.0), vec3<f32>(0.67, 0.73, 0.82), view.lighting.y);
    let sun = 0.97 * pixel.light * brightness(pixel.illumination.x) * view.lighting.x * sky_tint;
    let lamp = brightness(pixel.illumination.y) * vec3<f32>(0.94, 0.83, 0.68);
    var albedo = texel.rgb;
    let surface = pixel.layer >> 30u;
    if surface == 3u {
        if view.viewport.z == 3.0 {
            albedo = mix(albedo, vec3(0.49, 0.33, 0.18), 0.38);
        } else if view.viewport.z == 4.0 {
            albedo = mix(albedo, vec3(0.39, 0.33, 0.26), 0.80);
        }
    } else if surface > 0u {
        if view.viewport.z == 1.0 {
            albedo *= vec3(1.08, 1.12, 0.94);
        } else if view.viewport.z == 2.0 {
            albedo *= vec3(0.87, 1.04, 0.82);
        } else if view.viewport.z == 3.0 {
            albedo *= select(vec3(1.30, 0.95, 0.66), vec3(1.75, 0.82, 0.57), surface == 2u);
        } else if view.viewport.z == 4.0 {
            albedo = mix(albedo, vec3(0.78, 0.83, 0.86), select(0.65, 0.20, surface == 2u));
        }
    }
    if any(crack_normal > vec3(0.0)) {
        // Sample just inside the visible face to keep neighboring blocks out of the fracture.
        let cell = floor(pixel.world + clamp(ray, vec3(-1.0), vec3(1.0)) * 0.001);
        if all(cell == view.mining.xyz) {
            let local = clamp(pixel.world - cell, vec3(0.0), vec3(1.0));
            var uv = vec2(local.x, 1.0 - local.y);
            if crack_normal.y >= max(crack_normal.x, crack_normal.z) {
                uv = local.xz;
            } else if crack_normal.x > crack_normal.z {
                uv.x = local.z;
            }
            let crack = tile_pixel(uv, u32(view.mining.w));
            if crack.a >= 0.1 {
                albedo *= 2.0 * crack.rgb;
            }
        }
    }
    var color = pixel.tint * albedo * min(vec3(1.0), vec3(0.028, 0.030, 0.036) + sun + lamp);
    if view.clock.w > 0.0 {
        let depth = 1.0 / max(pixel.clip.w, 0.0001);
        let transmission = 0.82 * exp(-depth * 0.15);
        color = mix(water_fog(), color * vec3<f32>(0.43, 0.77, 0.88), transmission);
    }
    let fog_start = view.clock.y;
    if fog_end > 0.0 && range_sq > fog_start * fog_start {
        let fog = smoothstep(fog_start, fog_end, sqrt(range_sq));
        color = mix(color, sky_color(normalize(ray)), fog);
    }
    return vec4<f32>(color, texel.a);
}

@fragment
fn terrain_fragment(pixel: Fragment) -> @location(0) vec4<f32> {
    var crack_normal = vec3(0.0);
    if view.mining.w > 0.0 {
        crack_normal = abs(cross(dpdx(pixel.world), dpdy(pixel.world)));
    }
    return world_color(pixel, crack_normal);
}

@fragment
fn entity_fragment(pixel: Fragment) -> @location(0) vec4<f32> {
    return world_color(pixel, vec3(0.0));
}

struct OutlineFragment {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(linear) edge: f32,
}

@vertex
fn outline_vertex(@builtin(vertex_index) index: u32) -> OutlineFragment {
    let edge = index / 6u;
    let axis = edge / 4u;
    let low = view.selection_min.xyz - vec3<f32>(0.002);
    let high = view.selection_max.xyz + vec3<f32>(0.002);
    let upper_a = (edge & 1u) != 0u;
    let upper_b = (edge & 2u) != 0u;
    var start: vec3<f32>;
    var end: vec3<f32>;
    // FXC rejects stores through dynamically indexed vector components.
    switch axis {
        case 0u: {
            let y = select(low.y, high.y, upper_a);
            let z = select(low.z, high.z, upper_b);
            start = vec3<f32>(low.x, y, z);
            end = vec3<f32>(high.x, y, z);
        }
        case 1u: {
            let z = select(low.z, high.z, upper_a);
            let x = select(low.x, high.x, upper_b);
            start = vec3<f32>(x, low.y, z);
            end = vec3<f32>(x, high.y, z);
        }
        default: {
            let x = select(low.x, high.x, upper_a);
            let y = select(low.y, high.y, upper_b);
            start = vec3<f32>(x, y, low.z);
            end = vec3<f32>(x, y, high.z);
        }
    }
    var pa = view.projection_view * vec4<f32>(start, 1.0);
    var pb = view.projection_view * vec4<f32>(end, 1.0);
    if pa.z < 0.0 && pb.z < 0.0 {
        return OutlineFragment(vec4<f32>(2.0, 2.0, 2.0, 1.0), 1.0);
    }
    if pa.z < 0.0 {
        pa = mix(pa, pb, -pa.z / (pb.z - pa.z));
    }
    if pb.z < 0.0 {
        pb = mix(pb, pa, -pb.z / (pa.z - pb.z));
    }
    let delta = (pb.xy / pb.w - pa.xy / pa.w) / view.viewport.xy;
    let perpendicular = vec2<f32>(-delta.y, delta.x) / max(length(delta), 0.001);
    let corner = index % 6u;
    var clip = select(pa, pb, corner == 1u || corner == 4u || corner == 5u);
    let side = select(-1.0, 1.0, corner == 2u || corner == 3u || corner == 5u);
    clip = vec4<f32>(clip.xy + side * 0.9 * perpendicular * view.viewport.xy * clip.w,
                    max(clip.z - 0.00006 * clip.w, 0.0), clip.w);
    return OutlineFragment(clip, side);
}

@fragment
fn outline_fragment(pixel: OutlineFragment) -> @location(0) vec4<f32> {
    let coverage = 1.0 - smoothstep(0.32, 1.0, abs(pixel.edge));
    return vec4<f32>(0.033, 0.049, 0.040, 0.52 * coverage);
}

@vertex
fn crosshair_vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(-1, -1), vec2<f32>(1, -1), vec2<f32>(-1, 1),
        vec2<f32>(-1, 1), vec2<f32>(1, -1), vec2<f32>(1, 1)
    );
    let size = select(vec2<f32>(1.0, 8.0), vec2<f32>(8.0, 1.0), index < 6u);
    return vec4<f32>(corners[index % 6u] * size * view.viewport.xy, 0.0, 1.0);
}

@fragment
fn crosshair_fragment() -> @location(0) vec4<f32> {
    return vec4<f32>(0.97, 0.97, 0.89, 1.0);
}

struct HudFragment {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) tile: u32,
}

@vertex
fn hud_vertex(
    @location(0) position: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tile: u32,
) -> HudFragment {
    return HudFragment(vec4<f32>(position, 0.0, 1.0), color, uv, tile);
}

@fragment
fn hud_fragment(pixel: HudFragment) -> @location(0) vec4<f32> {
    if pixel.tile == 0xfffffffdu {
        let offset = abs(pixel.uv * 2.0 - vec2(1.0));
        let radius = length(offset * vec2(1.05, 0.94));
        let edge = smoothstep(0.48, 1.19, radius);
        return vec4(pixel.color.rgb, pixel.color.a * edge);
    }
    if pixel.tile == 0xfffffffeu {
        let coverage = textureLoad(glyphs, vec2<i32>(pixel.uv), 0).r;
        return vec4(pixel.color.rgb, pixel.color.a * coverage);
    }
    if pixel.tile != 0xffffffffu {
        return pixel.color * tile_pixel(pixel.uv, pixel.tile);
    }
    return pixel.color;
}

@vertex
fn hand_vertex(
    @location(0) position: vec4<f32>,
    @location(1) color: vec4<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tile: u32,
) -> HudFragment {
    return HudFragment(position, color, uv, tile);
}

@vertex
fn avatar_vertex(
    @location(0) position: vec4<f32>,
    @location(1) color: vec4<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tile: u32,
) -> HudFragment {
    return HudFragment(view.projection_view * position, color, uv, tile);
}

@fragment
fn hand_fragment(pixel: HudFragment) -> @location(0) vec4<f32> {
    var color = pixel.color;
    if pixel.tile != 0xffffffffu {
        color *= tile_pixel(pixel.uv, pixel.tile);
    }
    if color.a < 0.12 {
        discard;
    }
    if view.clock.w > 0.0 {
        color = vec4<f32>(
            mix(water_fog(), color.rgb * vec3<f32>(0.53, 0.80, 0.93), 0.83),
            color.a,
        );
    }
    return color;
}
