use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use rayon::prelude::*;

use super::{state::TerrainRawData, GRID, HEIGHT_SCALE, WORLD_SIZE};

pub fn is_valid_elev(v: f32) -> bool {
    v.is_finite() && v > -500.0 && v < 9000.0
}

pub fn build_terrain_mesh(data: &TerrainRawData) -> Mesh {
    let src_w = data.width;
    let src_h = data.height;
    let heights = &data.heights;

    let step_x = src_w as f32 / GRID as f32;
    let step_y = src_h as f32 / GRID as f32;
    let half = (step_x / 4.0).max(1.0).round() as i32;

    let mut samples: Vec<f32> = (0..GRID * GRID)
        .into_par_iter()
        .map(|idx| {
            let gy = idx / GRID;
            let gx = idx % GRID;
            let cx = (gx as f32 * step_x).round() as i32;
            let cy = (gy as f32 * step_y).round() as i32;
            let mut sum = 0.0f32;
            let mut n = 0u32;
            for dy in -half..=half {
                for dx in -half..=half {
                    let px = (cx + dx).clamp(0, src_w as i32 - 1) as usize;
                    let py = (cy + dy).clamp(0, src_h as i32 - 1) as usize;
                    let v = heights[py * src_w + px];
                    if is_valid_elev(v) {
                        sum += v;
                        n += 1;
                    }
                }
            }
            if n > 0 { sum / n as f32 } else { f32::NAN }
        })
        .collect();

    let mut min_h = f32::INFINITY;
    let mut max_h = f32::NEG_INFINITY;
    for &v in &samples {
        if is_valid_elev(v) {
            if v < min_h { min_h = v; }
            if v > max_h { max_h = v; }
        }
    }
    let h_range = (max_h - min_h).max(1.0);

    let valid_count = samples.iter().filter(|&&v| is_valid_elev(v)).count();
    let coverage = 100.0 * valid_count as f32 / (GRID * GRID) as f32;
    info!(
        "[terrain] {}×{} grid: {} valid cells ({:.1}% coverage), elev {:.1}–{:.1} m",
        GRID, GRID, valid_count, coverage, min_h, max_h
    );

    let mut nodata = vec![0.0f32; GRID * GRID];
    for i in 0..samples.len() {
        if !is_valid_elev(samples[i]) {
            nodata[i] = 1.0;
            samples[i] = min_h;
        }
    }

    let vert_count = GRID * GRID;
    let verts: Vec<([f32; 3], [f32; 2], [f32; 4])> = (0..vert_count)
        .into_par_iter()
        .map(|idx| {
            let gy = idx / GRID;
            let gx = idx % GRID;
            let x = (gx as f32 / (GRID - 1) as f32 - 0.5) * WORLD_SIZE;
            let z = (gy as f32 / (GRID - 1) as f32 - 0.5) * WORLD_SIZE;
            let y = ((samples[idx] - min_h) / h_range) * HEIGHT_SCALE;
            let uv = [gx as f32 / (GRID - 1) as f32, gy as f32 / (GRID - 1) as f32];
            ([x, y, z], uv, [1.0, 1.0, 1.0, nodata[idx]])
        })
        .collect();

    let mut positions = Vec::with_capacity(vert_count);
    let mut uvs = Vec::with_capacity(vert_count);
    let mut colors: Vec<[f32; 4]> = Vec::with_capacity(vert_count);
    for (p, u, c) in verts {
        positions.push(p);
        uvs.push(u);
        colors.push(c);
    }

    let quad_count = (GRID - 1) * (GRID - 1);
    let mut indices: Vec<u32> = Vec::with_capacity(quad_count * 6);
    for gy in 0..(GRID - 1) {
        for gx in 0..(GRID - 1) {
            let tl = (gy * GRID + gx) as u32;
            let tr = tl + 1;
            let bl = tl + GRID as u32;
            let br = bl + 1;
            indices.extend_from_slice(&[tl, bl, tr, tr, bl, br]);
        }
    }

    // Analytical normals via finite differences — O(N), parallelised.
    // normal = normalize(h(x-1,y) - h(x+1,y),  2*cell,  h(x,y-1) - h(x,y+1))
    let cell = WORLD_SIZE / (GRID - 1) as f32;
    let normals: Vec<[f32; 3]> = (0..GRID * GRID)
        .into_par_iter()
        .map(|idx| {
            let gy = idx / GRID;
            let gx = idx % GRID;
            let get_y = |x: usize, y: usize| positions[y * GRID + x][1];
            let hl = if gx > 0          { get_y(gx - 1, gy) } else { get_y(gx, gy) };
            let hr = if gx < GRID - 1   { get_y(gx + 1, gy) } else { get_y(gx, gy) };
            let hu = if gy > 0          { get_y(gx, gy - 1) } else { get_y(gx, gy) };
            let hd = if gy < GRID - 1   { get_y(gx, gy + 1) } else { get_y(gx, gy) };
            let nx = hl - hr;
            let ny = 2.0 * cell;
            let nz = hu - hd;
            let len = (nx * nx + ny * ny + nz * nz).sqrt();
            [nx / len, ny / len, nz / len]
        })
        .collect();

    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}
