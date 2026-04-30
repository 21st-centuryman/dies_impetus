// Terrain fragment shader — contour lines + diffuse + circular clip
// Nodata flag is encoded in vertex color alpha (1.0 = nodata/water).

#import bevy_pbr::forward_io::VertexOutput

struct TerrainMaterial {
    // x = contour_spacing; yzw = padding
    params:        vec4<f32>,
    ground_color:  vec4<f32>,  // xyz = rgb
    contour_color: vec4<f32>,  // xyz = rgb
};

@group(#{MATERIAL_BIND_GROUP}) @binding(0)
var<uniform> material: TerrainMaterial;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let contour_spacing = material.params.x;
    let ground_rgb      = material.ground_color.xyz;
    let contour_rgb     = material.contour_color.xyz;

    // ── Circular clip ──────────────────────────────────────────────────────
    // UV goes 0→1; map to -1→1, discard outside unit circle.
    let uv_c = in.uv * 2.0 - vec2<f32>(1.0);
    if length(uv_c) > 1.0 {
        discard;
    }

    // ── Nodata / water cells ───────────────────────────────────────────────
    // Alpha channel of vertex color carries the nodata flag (1.0 = nodata).
#ifdef VERTEX_COLORS
    let nodata = in.color.a;
#else
    let nodata = 0.0;
#endif
    if nodata > 0.5 {
        return vec4<f32>(ground_rgb, 1.0);
    }

    // ── Diffuse lighting ───────────────────────────────────────────────────
    let light_dir    = normalize(vec3<f32>(-0.50, 0.70, 0.50));
    let world_normal = normalize(in.world_normal);
    let diffuse      = max(dot(world_normal, light_dir), 0.0);
    let light        = 0.52 + diffuse * 0.48;
    let terrain_rgb  = ground_rgb * light;

    // ── Contour lines ──────────────────────────────────────────────────────
    // World-space Y is the displaced terrain height.
    let h           = in.world_position.y;
    let contour     = h % contour_spacing;
    let fw          = abs(dpdx(h)) + abs(dpdy(h));
    let line_width  = max(fw * 1.5, 0.0001);
    let dist_to_iso = min(contour, contour_spacing - contour);
    let line        = 1.0 - smoothstep(0.0, line_width, dist_to_iso);

    let out_rgb = mix(terrain_rgb, contour_rgb, line);
    return vec4<f32>(out_rgb, 1.0);
}
