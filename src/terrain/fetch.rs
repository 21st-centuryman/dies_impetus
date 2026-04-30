//! Fetches terrain elevation data directly from a STAC API.
//! Pure-Rust — no GDAL or other C system libraries required.
//!
//! Steps:
//!   1. OAuth2 client-credentials → access token
//!   2. STAC /search with a bbox around the target point
//!   3. Download GeoTIFF tiles, read pixels + geotransform + EPSG with `tiff`
//!   4. Reproject each output pixel to native tile CRS with `proj4rs`, bilinear sample
//!   5. Subtract the minimum elevation (normalisation)
//!
//! Credentials are loaded from a `.env` file next to `Cargo.toml`.
//! See `.env.example` for the required keys.

use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};

use bevy::log::{error, info, warn};
use indicatif::{ProgressBar, ProgressStyle};
use rayon::prelude::*;

use super::state::TerrainRawData;

// ─── Progress bar ─────────────────────────────────────────────────────────────

fn make_bar(n: u64, label: &str) -> ProgressBar {
    let bar = ProgressBar::new(n);
    bar.set_style(
        ProgressStyle::with_template(
            "  {spinner:.cyan} {msg:<18} [{bar:38.cyan/blue}] {pos:>3}/{len}  ({elapsed})",
        )
        .unwrap()
        .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏", "✓"])
        .progress_chars("█▉ "),
    );
    bar.set_message(label.to_string());
    bar.enable_steady_tick(std::time::Duration::from_millis(80));
    bar
}

// ─── Config ───────────────────────────────────────────────────────────────────

pub struct FetchConfig {
    pub token_url: String,
    pub secret: String,
    pub stac_search_url: String,
    pub radius_km: f64,
    pub output_size: usize,
    pub ssl_verify: bool,
}

impl FetchConfig {
    pub fn from_env() -> Result<Self, String> {
        Ok(Self {
            token_url: std::env::var("STAC_TOKEN_URL")
                .map_err(|_| "STAC_TOKEN_URL not set — check .env")?,
            secret: std::env::var("SECRET").map_err(|_| "SECRET not set — check .env")?,
            stac_search_url: std::env::var("STAC_SEARCH_URL")
                .map_err(|_| "STAC_SEARCH_URL not set — check .env")?,
            radius_km: std::env::var("RADIUS_KM")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(30.0),
            output_size: std::env::var("OUTPUT_SIZE")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(4096),
            ssl_verify: std::env::var("SSL_VERIFY")
                .map(|v| v.to_lowercase() != "false")
                .unwrap_or(true),
        })
    }
}

// ─── HTTP agent ───────────────────────────────────────────────────────────────

fn build_agent(ssl_verify: bool) -> ureq::Agent {
    #[cfg(feature = "insecure-tls")]
    if !ssl_verify {
        use std::sync::Arc;
        let connector = native_tls::TlsConnector::builder()
            .danger_accept_invalid_certs(true)
            .build()
            .expect("TLS connector");
        return ureq::AgentBuilder::new()
            .tls_connector(Arc::new(connector))
            .build();
    }

    #[cfg(not(feature = "insecure-tls"))]
    if !ssl_verify {
        warn!(
            "[fetch] SSL_VERIFY=false requested but the `insecure-tls` feature is not enabled; \
             using verified TLS. Rebuild with `cargo build --features insecure-tls` to allow \
             self-signed certs."
        );
    }

    ureq::agent()
}

// ─── Auth ─────────────────────────────────────────────────────────────────────

fn get_token(agent: &ureq::Agent, config: &FetchConfig) -> Result<String, String> {
    let resp = agent
        .post(&config.token_url)
        .set("Authorization", &format!("Basic {}", config.secret))
        .send_form(&[("grant_type", "client_credentials")])
        .map_err(|e| format!("token request failed: {e}"))?;

    let body = resp.into_string().map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    json["access_token"]
        .as_str()
        .map(String::from)
        .ok_or_else(|| format!("No access_token in response: {json}"))
}

// ─── STAC search ──────────────────────────────────────────────────────────────

fn bbox_from_center(lat: f64, lon: f64, radius_km: f64) -> (f64, f64, f64, f64) {
    let km_per_deg_lat = 111.32;
    let km_per_deg_lon = 111.32 * lat.to_radians().cos();
    let dlat = radius_km / km_per_deg_lat;
    let dlon = radius_km / km_per_deg_lon;
    (lon - dlon, lat - dlat, lon + dlon, lat + dlat)
}

fn stac_search(
    agent: &ureq::Agent,
    config: &FetchConfig,
    token: &str,
    bbox: (f64, f64, f64, f64),
) -> Result<Vec<String>, String> {
    let bbox_str = format!("{},{},{},{}", bbox.0, bbox.1, bbox.2, bbox.3);
    let mut urls: Vec<String> = Vec::new();
    let mut next_url: Option<String> = None;
    let mut page = 0u32;
    let mut first = true;

    loop {
        let url = next_url.as_deref().unwrap_or(&config.stac_search_url);
        let mut req = agent
            .get(url)
            .set("Authorization", &format!("Bearer {token}"));
        if first {
            req = req.query("bbox", &bbox_str).query("limit", "100");
            first = false;
        }

        let resp = req.call().map_err(|e| format!("STAC search failed: {e}"))?;
        let body = resp.into_string().map_err(|e| e.to_string())?;
        let data: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
        page += 1;

        let features = data["features"].as_array().cloned().unwrap_or_default();
        info!("[stac] page {page}: {} features", features.len());

        for feature in &features {
            let Some(assets) = feature["assets"].as_object() else {
                continue;
            };
            for (_, asset) in assets {
                let href = match asset["href"].as_str() {
                    Some(h) if !h.is_empty() => h,
                    _ => continue,
                };
                let asset_type = asset["type"].as_str().unwrap_or("").to_lowercase();
                let roles: Vec<&str> = asset["roles"]
                    .as_array()
                    .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
                    .unwrap_or_default();
                let hl = href.to_lowercase();
                if asset_type.contains("tiff")
                    || asset_type.contains("geotiff")
                    || roles.contains(&"data")
                    || hl.ends_with(".tif")
                    || hl.ends_with(".tiff")
                {
                    urls.push(href.to_string());
                }
            }
        }

        next_url = data["links"]
            .as_array()
            .and_then(|ls| ls.iter().find(|l| l["rel"] == "next"))
            .and_then(|link| link["href"].as_str())
            .map(String::from);

        if next_url.is_none() {
            break;
        }
    }

    urls.sort();
    urls.dedup();
    info!(
        "[stac] {} unique asset URLs across {page} page(s)",
        urls.len()
    );
    Ok(urls)
}

// ─── Tile download ────────────────────────────────────────────────────────────

fn url_hash(url: &str) -> u64 {
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    h.finish()
}

fn download_tile(agent: &ureq::Agent, token: &str, url: &str) -> Result<PathBuf, String> {
    let path = std::env::temp_dir().join(format!("terrain_{:016x}.tif", url_hash(url)));

    let resp = agent
        .get(url)
        .set("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("download failed: {e}"))?;

    let mut bytes = Vec::new();
    resp.into_reader()
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;

    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

// ─── Raw TIFF reader ──────────────────────────────────────────────────────────
//
// Reads geospatial metadata tags AND decodes pixel data entirely from raw bytes.
// This avoids the `tiff` crate which (a) silently drops unknown tags and
// (b) doesn't support horizontal predictor for float32 (deflate-compressed COGs).
//
// Supports: classic TIFF (magic=42), deflate/zlib compression, no compression,
//           horizontal predictor (predictor=2) for float32 and int16 samples.

fn rd_u16(buf: &[u8], off: usize, le: bool) -> u16 {
    let b: [u8; 2] = buf[off..off + 2].try_into().unwrap();
    if le {
        u16::from_le_bytes(b)
    } else {
        u16::from_be_bytes(b)
    }
}
fn rd_u32(buf: &[u8], off: usize, le: bool) -> u32 {
    let b: [u8; 4] = buf[off..off + 4].try_into().unwrap();
    if le {
        u32::from_le_bytes(b)
    } else {
        u32::from_be_bytes(b)
    }
}
fn rd_i32(buf: &[u8], off: usize, le: bool) -> i32 {
    let b: [u8; 4] = buf[off..off + 4].try_into().unwrap();
    if le {
        i32::from_le_bytes(b)
    } else {
        i32::from_be_bytes(b)
    }
}
fn rd_f32(buf: &[u8], off: usize, le: bool) -> f32 {
    let b: [u8; 4] = buf[off..off + 4].try_into().unwrap();
    if le {
        f32::from_le_bytes(b)
    } else {
        f32::from_be_bytes(b)
    }
}
fn rd_f64(buf: &[u8], off: usize, le: bool) -> f64 {
    let b: [u8; 8] = buf[off..off + 8].try_into().unwrap();
    if le {
        f64::from_le_bytes(b)
    } else {
        f64::from_be_bytes(b)
    }
}

/// Read an array of f64 from a TIFF tag entry. Handles DOUBLE, FLOAT, SHORT,
/// LONG, RATIONAL, SRATIONAL — covers every type used for geotransform tags.
fn read_tag_f64s(
    f: &mut File,
    val_field: &[u8; 4], // the 4-byte value/offset field from the IFD entry
    type_id: u16,
    count: usize,
    le: bool,
) -> Vec<f64> {
    use std::io::{Read, Seek, SeekFrom};

    let (bytes_each, always_offset) = match type_id {
        3 => (2usize, false), // SHORT   (u16)
        4 => (4, false),      // LONG    (u32)
        5 => (8, true),       // RATIONAL  (u32 num / u32 den)
        10 => (8, true),      // SRATIONAL (i32 num / i32 den)
        11 => (4, false),     // FLOAT   (f32)
        12 => (8, true),      // DOUBLE  (f64)
        _ => return vec![],
    };

    let total = bytes_each * count;
    let raw: Vec<u8> = if !always_offset && total <= 4 {
        val_field[..total].to_vec()
    } else {
        let offset = rd_u32(val_field, 0, le) as u64;
        let mut buf = vec![0u8; total];
        if f.seek(SeekFrom::Start(offset)).is_err() {
            return vec![];
        }
        if f.read_exact(&mut buf).is_err() {
            return vec![];
        }
        buf
    };

    (0..count)
        .map(|i| {
            let o = i * bytes_each;
            match type_id {
                3 => rd_u16(&raw, o, le) as f64,
                4 => rd_u32(&raw, o, le) as f64,
                5 => {
                    let den = rd_u32(&raw, o + 4, le) as f64;
                    if den == 0.0 {
                        f64::NAN
                    } else {
                        rd_u32(&raw, o, le) as f64 / den
                    }
                }
                10 => {
                    let den = rd_i32(&raw, o + 4, le) as f64;
                    if den == 0.0 {
                        f64::NAN
                    } else {
                        rd_i32(&raw, o, le) as f64 / den
                    }
                }
                11 => rd_f32(&raw, o, le) as f64,
                12 => rd_f64(&raw, o, le),
                _ => f64::NAN,
            }
        })
        .collect()
}

/// Read an array of u16 from a SHORT-typed TIFF tag.
fn read_tag_u16s(
    f: &mut File,
    val_field: &[u8; 4],
    type_id: u16,
    count: usize,
    le: bool,
) -> Vec<u16> {
    use std::io::{Read, Seek, SeekFrom};

    if type_id != 3 {
        return vec![];
    }
    let total = count * 2;
    let raw: Vec<u8> = if total <= 4 {
        val_field[..total].to_vec()
    } else {
        let offset = rd_u32(val_field, 0, le) as u64;
        let mut buf = vec![0u8; total];
        if f.seek(SeekFrom::Start(offset)).is_err() {
            return vec![];
        }
        if f.read_exact(&mut buf).is_err() {
            return vec![];
        }
        buf
    };
    (0..count).map(|i| rd_u16(&raw, i * 2, le)).collect()
}

/// Read an array of u32 from a SHORT- or LONG-typed TIFF tag.
fn read_tag_u32s(
    f: &mut File,
    val_field: &[u8; 4],
    type_id: u16,
    count: usize,
    le: bool,
) -> Vec<u32> {
    use std::io::{Read, Seek, SeekFrom};

    let bytes_each: usize = match type_id {
        3 => 2, // SHORT
        4 => 4, // LONG
        _ => return vec![],
    };
    let total = bytes_each * count;
    let raw: Vec<u8> = if total <= 4 {
        val_field[..total].to_vec()
    } else {
        let offset = rd_u32(val_field, 0, le) as u64;
        let mut buf = vec![0u8; total];
        if f.seek(SeekFrom::Start(offset)).is_err() {
            return vec![];
        }
        if f.read_exact(&mut buf).is_err() {
            return vec![];
        }
        buf
    };
    (0..count)
        .map(|i| {
            let o = i * bytes_each;
            if bytes_each == 2 {
                rd_u16(&raw, o, le) as u32
            } else {
                rd_u32(&raw, o, le)
            }
        })
        .collect()
}

/// Read a NUL-terminated ASCII TIFF tag as a String.
fn read_tag_ascii(f: &mut File, val_field: &[u8; 4], count: usize, le: bool) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};

    let raw: Vec<u8> = if count <= 4 {
        val_field[..count].to_vec()
    } else {
        let offset = rd_u32(val_field, 0, le) as u64;
        let mut buf = vec![0u8; count];
        f.seek(SeekFrom::Start(offset)).ok()?;
        f.read_exact(&mut buf).ok()?;
        buf
    };
    String::from_utf8(raw).ok()
}

// GeoKey IDs (inside GeoKeyDirectory tag 34735)
const GEO_KEY_GEOGRAPHIC_TYPE: u16 = 2048;
const GEO_KEY_PROJECTED_CS: u16 = 3072;

fn parse_epsg(geo_key_dir: &[u16]) -> Option<u32> {
    if geo_key_dir.len() < 4 {
        return None;
    }
    let n = geo_key_dir[3] as usize;
    for i in 0..n {
        let base = 4 + i * 4;
        if base + 3 >= geo_key_dir.len() {
            break;
        }
        let key_id = geo_key_dir[base];
        let location = geo_key_dir[base + 1]; // 0 = value inline in ValueOffset field
        let value = geo_key_dir[base + 3];
        if (key_id == GEO_KEY_PROJECTED_CS || key_id == GEO_KEY_GEOGRAPHIC_TYPE) && location == 0 {
            return Some(value as u32);
        }
    }
    None
}

// ─── GeoTIFF tile reader ──────────────────────────────────────────────────────

struct TileData {
    width: usize,
    height: usize,
    /// Affine geotransform: [x_origin, px_w, x_skew, y_origin, y_skew, px_h]
    /// px_h is negative for north-up rasters.
    gt: [f64; 6],
    epsg: u32,
    nodata: Option<f32>,
    pixels: Vec<f32>,
}

fn decompress(data: &[u8], compression: u16) -> Result<Vec<u8>, String> {
    match compression {
        1 => Ok(data.to_vec()),
        8 | 32946 => {
            use flate2::read::ZlibDecoder;
            let mut dec = ZlibDecoder::new(data);
            let mut out = Vec::new();
            dec.read_to_end(&mut out)
                .map_err(|e| format!("deflate: {e}"))?;
            Ok(out)
        }
        c => Err(format!(
            "unsupported compression {c} (only deflate/none supported)"
        )),
    }
}

/// Undo horizontal differencing predictor (predictor=2) for 32-bit samples.
/// The TIFF spec applies integer differencing to the bit-pattern of each sample.
fn undo_predictor_u32(data: &mut [u8], width: usize, le: bool) {
    for row in data.chunks_mut(width * 4) {
        let mut prev: u32 = 0;
        for chunk in row.chunks_mut(4) {
            if chunk.len() < 4 {
                break;
            }
            let diff = if le {
                u32::from_le_bytes(chunk.try_into().unwrap())
            } else {
                u32::from_be_bytes(chunk.try_into().unwrap())
            };
            let val = diff.wrapping_add(prev);
            if le {
                chunk.copy_from_slice(&val.to_le_bytes());
            } else {
                chunk.copy_from_slice(&val.to_be_bytes());
            }
            prev = val;
        }
    }
}

/// Undo horizontal differencing predictor for 16-bit samples.
fn undo_predictor_u16(data: &mut [u8], width: usize, le: bool) {
    for row in data.chunks_mut(width * 2) {
        let mut prev: u16 = 0;
        for chunk in row.chunks_mut(2) {
            if chunk.len() < 2 {
                break;
            }
            let diff = if le {
                u16::from_le_bytes(chunk.try_into().unwrap())
            } else {
                u16::from_be_bytes(chunk.try_into().unwrap())
            };
            let val = diff.wrapping_add(prev);
            if le {
                chunk.copy_from_slice(&val.to_le_bytes());
            } else {
                chunk.copy_from_slice(&val.to_be_bytes());
            }
            prev = val;
        }
    }
}

fn read_geotiff(path: &Path) -> Result<TileData, String> {
    use std::io::{Read, Seek, SeekFrom};

    let mut f = File::open(path).map_err(|e| format!("open {path:?}: {e}"))?;

    // ── TIFF header ───────────────────────────────────────────────────────────
    let mut hdr = [0u8; 8];
    f.read_exact(&mut hdr).map_err(|e| e.to_string())?;
    let le = match &hdr[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return Err(format!("not a TIFF: {path:?}")),
    };
    if rd_u16(&hdr, 2, le) != 42 {
        return Err(format!("BigTIFF / unsupported magic in {path:?}"));
    }
    let ifd_off = rd_u32(&hdr, 4, le) as u64;

    // ── Read IFD ──────────────────────────────────────────────────────────────
    f.seek(SeekFrom::Start(ifd_off))
        .map_err(|e| e.to_string())?;
    let mut cnt_buf = [0u8; 2];
    f.read_exact(&mut cnt_buf).map_err(|e| e.to_string())?;
    let n_entries = rd_u16(&cnt_buf, 0, le) as usize;
    let mut ifd = vec![0u8; n_entries * 12];
    f.read_exact(&mut ifd).map_err(|e| e.to_string())?;

    // ── Parse all tags ────────────────────────────────────────────────────────
    let mut width: u32 = 0;
    let mut height: u32 = 0;
    let mut bits_per_sample: u16 = 32;
    let mut sample_format: u16 = 3; // 1=uint, 2=int, 3=float
    let mut compression: u16 = 1;
    let mut predictor: u16 = 1;
    let mut tile_w: u32 = 0;
    let mut tile_h: u32 = 0;
    let mut tile_offsets: Vec<u32> = vec![];
    let mut tile_byte_counts: Vec<u32> = vec![];
    let mut rows_per_strip: u32 = 0;
    let mut strip_offsets: Vec<u32> = vec![];
    let mut strip_byte_counts: Vec<u32> = vec![];

    let mut scale: Vec<f64> = vec![];
    let mut tiepoint: Vec<f64> = vec![];
    let mut model_xform: Vec<f64> = vec![];
    let mut geo_key_dir: Vec<u16> = vec![];
    let mut nodata_str: Option<String> = None;

    for i in 0..n_entries {
        let e = i * 12;
        let tag_id = rd_u16(&ifd, e, le);
        let type_id = rd_u16(&ifd, e + 2, le);
        let count = rd_u32(&ifd, e + 4, le) as usize;
        let vf: [u8; 4] = ifd[e + 8..e + 12].try_into().unwrap();

        match tag_id {
            256 => {
                width = read_tag_u32s(&mut f, &vf, type_id, 1, le)
                    .into_iter()
                    .next()
                    .unwrap_or(0)
            }
            257 => {
                height = read_tag_u32s(&mut f, &vf, type_id, 1, le)
                    .into_iter()
                    .next()
                    .unwrap_or(0)
            }
            258 => {
                bits_per_sample = read_tag_u16s(&mut f, &vf, type_id, 1, le)
                    .into_iter()
                    .next()
                    .unwrap_or(32)
            }
            259 => {
                compression = read_tag_u16s(&mut f, &vf, type_id, 1, le)
                    .into_iter()
                    .next()
                    .unwrap_or(1)
            }
            273 => strip_offsets = read_tag_u32s(&mut f, &vf, type_id, count, le),
            278 => {
                rows_per_strip = read_tag_u32s(&mut f, &vf, type_id, 1, le)
                    .into_iter()
                    .next()
                    .unwrap_or(0)
            }
            279 => strip_byte_counts = read_tag_u32s(&mut f, &vf, type_id, count, le),
            317 => {
                predictor = read_tag_u16s(&mut f, &vf, type_id, 1, le)
                    .into_iter()
                    .next()
                    .unwrap_or(1)
            }
            322 => {
                tile_w = read_tag_u32s(&mut f, &vf, type_id, 1, le)
                    .into_iter()
                    .next()
                    .unwrap_or(0)
            }
            323 => {
                tile_h = read_tag_u32s(&mut f, &vf, type_id, 1, le)
                    .into_iter()
                    .next()
                    .unwrap_or(0)
            }
            324 => tile_offsets = read_tag_u32s(&mut f, &vf, type_id, count, le),
            325 => tile_byte_counts = read_tag_u32s(&mut f, &vf, type_id, count, le),
            339 => {
                sample_format = read_tag_u16s(&mut f, &vf, type_id, 1, le)
                    .into_iter()
                    .next()
                    .unwrap_or(3)
            }
            33550 => scale = read_tag_f64s(&mut f, &vf, type_id, count, le),
            33922 => tiepoint = read_tag_f64s(&mut f, &vf, type_id, count, le),
            34264 => model_xform = read_tag_f64s(&mut f, &vf, type_id, count, le),
            34735 => geo_key_dir = read_tag_u16s(&mut f, &vf, type_id, count, le),
            42113 => nodata_str = read_tag_ascii(&mut f, &vf, count, le),
            _ => {}
        }
    }

    // ── Geotransform ──────────────────────────────────────────────────────────
    let gt = if scale.len() >= 2 && tiepoint.len() >= 6 {
        let px_w = scale[0];
        let px_h = -scale[1];
        let x0 = tiepoint[3] - tiepoint[0] * px_w;
        let y0 = tiepoint[4] - tiepoint[1] * px_h;
        [x0, px_w, 0.0, y0, 0.0, px_h]
    } else if model_xform.len() >= 16 {
        [
            model_xform[3],
            model_xform[0],
            model_xform[1],
            model_xform[7],
            model_xform[4],
            model_xform[5],
        ]
    } else {
        return Err(format!("no geotransform tags in {path:?}"));
    };

    let epsg = parse_epsg(&geo_key_dir).unwrap_or(0);
    let nodata = nodata_str
        .as_deref()
        .and_then(|s| s.trim_matches('\0').trim().parse::<f32>().ok());

    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 {
        return Err(format!("zero dimensions in {path:?}"));
    }

    // ── Decode pixels ─────────────────────────────────────────────────────────
    let mut pixels = vec![0.0f32; w * h];

    let tiled = tile_w > 0 && tile_h > 0 && !tile_offsets.is_empty();

    if tiled {
        let tw = tile_w as usize;
        let th = tile_h as usize;
        let n_tiles_x = (w + tw - 1) / tw;
        let n_tiles_y = (h + th - 1) / th;

        for ty in 0..n_tiles_y {
            for tx in 0..n_tiles_x {
                let idx = ty * n_tiles_x + tx;
                if idx >= tile_offsets.len() {
                    break;
                }

                let offset = tile_offsets[idx] as u64;
                let byte_count = tile_byte_counts.get(idx).copied().unwrap_or(0) as usize;

                let mut compressed = vec![0u8; byte_count];
                f.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
                f.read_exact(&mut compressed).map_err(|e| e.to_string())?;

                let mut raw = decompress(&compressed, compression)?;

                if predictor == 2 {
                    match bits_per_sample {
                        32 => undo_predictor_u32(&mut raw, tw, le),
                        16 => undo_predictor_u16(&mut raw, tw, le),
                        _ => {}
                    }
                }

                let tile_px = raw_to_f32(&raw, bits_per_sample, sample_format, le);

                let dst_x = tx * tw;
                let dst_y = ty * th;
                let copy_w = tw.min(w.saturating_sub(dst_x));
                let copy_h = th.min(h.saturating_sub(dst_y));

                for row in 0..copy_h {
                    let src = row * tw;
                    let dst = (dst_y + row) * w + dst_x;
                    pixels[dst..dst + copy_w].copy_from_slice(&tile_px[src..src + copy_w]);
                }
            }
        }
    } else {
        // Stripped
        let rps = if rows_per_strip > 0 {
            rows_per_strip as usize
        } else {
            h
        };
        let mut current_row = 0usize;

        for (strip_idx, (&offset, &byte_count)) in strip_offsets
            .iter()
            .zip(strip_byte_counts.iter())
            .enumerate()
        {
            let _ = strip_idx;
            let mut compressed = vec![0u8; byte_count as usize];
            f.seek(SeekFrom::Start(offset as u64))
                .map_err(|e| e.to_string())?;
            f.read_exact(&mut compressed).map_err(|e| e.to_string())?;

            let mut raw = decompress(&compressed, compression)?;
            let strip_rows = rps.min(h.saturating_sub(current_row));

            if predictor == 2 {
                match bits_per_sample {
                    32 => undo_predictor_u32(&mut raw, w, le),
                    16 => undo_predictor_u16(&mut raw, w, le),
                    _ => {}
                }
            }

            let strip_px = raw_to_f32(&raw, bits_per_sample, sample_format, le);
            let dst = current_row * w;
            let count = (strip_rows * w).min(strip_px.len());
            pixels[dst..dst + count].copy_from_slice(&strip_px[..count]);

            current_row += strip_rows;
            if current_row >= h {
                break;
            }
        }
    }

    Ok(TileData {
        width: w,
        height: h,
        gt,
        epsg,
        nodata,
        pixels,
    })
}

/// Convert raw bytes to f32 pixels given the TIFF sample type.
fn raw_to_f32(raw: &[u8], bits: u16, sample_format: u16, le: bool) -> Vec<f32> {
    match (bits, sample_format) {
        (32, 3) => raw.chunks_exact(4).map(|c| rd_f32(c, 0, le)).collect(),
        (32, _) => raw
            .chunks_exact(4)
            .map(|c| rd_u32(c, 0, le) as f32)
            .collect(),
        (16, 2) => raw
            .chunks_exact(2)
            .map(|c| rd_u16(c, 0, le) as i16 as f32)
            .collect(),
        (16, _) => raw
            .chunks_exact(2)
            .map(|c| rd_u16(c, 0, le) as f32)
            .collect(),
        (8, _) => raw.iter().map(|&b| b as f32).collect(),
        _ => vec![],
    }
}

// ─── CRS lookup ───────────────────────────────────────────────────────────────

/// Proj4 strings for EPSG codes common in Scandinavia + WGS84/ETRS89 UTM zones.
/// proj4rs uses radians for geographic (+proj=longlat) input/output.
fn epsg_to_proj4(epsg: u32) -> Option<&'static str> {
    match epsg {
        4326 | 4258 => Some("+proj=longlat +datum=WGS84 +no_defs"),
        // SWEREF99 TM — Swedish national grid
        3006 => Some("+proj=utm +zone=33 +ellps=GRS80 +towgs84=0,0,0,0,0,0,0 +units=m +no_defs"),
        // SWEREF99 local zones 12 00 – 23 15
        3007 => Some(
            "+proj=tmerc +lat_0=0 +lon_0=12    +k=1 +x_0=150000 +y_0=0 +ellps=GRS80 +units=m +no_defs",
        ),
        3008 => Some(
            "+proj=tmerc +lat_0=0 +lon_0=13.5  +k=1 +x_0=150000 +y_0=0 +ellps=GRS80 +units=m +no_defs",
        ),
        3009 => Some(
            "+proj=tmerc +lat_0=0 +lon_0=15    +k=1 +x_0=150000 +y_0=0 +ellps=GRS80 +units=m +no_defs",
        ),
        3010 => Some(
            "+proj=tmerc +lat_0=0 +lon_0=16.5  +k=1 +x_0=150000 +y_0=0 +ellps=GRS80 +units=m +no_defs",
        ),
        3011 => Some(
            "+proj=tmerc +lat_0=0 +lon_0=18    +k=1 +x_0=150000 +y_0=0 +ellps=GRS80 +units=m +no_defs",
        ),
        3012 => Some(
            "+proj=tmerc +lat_0=0 +lon_0=14.25 +k=1 +x_0=150000 +y_0=0 +ellps=GRS80 +units=m +no_defs",
        ),
        3013 => Some(
            "+proj=tmerc +lat_0=0 +lon_0=15.75 +k=1 +x_0=150000 +y_0=0 +ellps=GRS80 +units=m +no_defs",
        ),
        3014 => Some(
            "+proj=tmerc +lat_0=0 +lon_0=17.25 +k=1 +x_0=150000 +y_0=0 +ellps=GRS80 +units=m +no_defs",
        ),
        3015 => Some(
            "+proj=tmerc +lat_0=0 +lon_0=18.75 +k=1 +x_0=150000 +y_0=0 +ellps=GRS80 +units=m +no_defs",
        ),
        3016 => Some(
            "+proj=tmerc +lat_0=0 +lon_0=20.25 +k=1 +x_0=150000 +y_0=0 +ellps=GRS80 +units=m +no_defs",
        ),
        3017 => Some(
            "+proj=tmerc +lat_0=0 +lon_0=21.75 +k=1 +x_0=150000 +y_0=0 +ellps=GRS80 +units=m +no_defs",
        ),
        3018 => Some(
            "+proj=tmerc +lat_0=0 +lon_0=23.25 +k=1 +x_0=150000 +y_0=0 +ellps=GRS80 +units=m +no_defs",
        ),
        // WGS84 UTM zones common in N Europe
        25832 | 32632 => Some("+proj=utm +zone=32 +datum=WGS84 +units=m +no_defs"),
        25833 | 32633 => Some("+proj=utm +zone=33 +datum=WGS84 +units=m +no_defs"),
        25834 | 32634 => Some("+proj=utm +zone=34 +datum=WGS84 +units=m +no_defs"),
        // ETRS89 UTM
        3044 => Some("+proj=utm +zone=32 +ellps=GRS80 +units=m +no_defs"),
        3045 => Some("+proj=utm +zone=33 +ellps=GRS80 +units=m +no_defs"),
        3046 => Some("+proj=utm +zone=34 +ellps=GRS80 +units=m +no_defs"),
        _ => None,
    }
}

// ─── Merge + reproject ────────────────────────────────────────────────────────

fn merge_and_reproject(
    tiles: &[TileData],
    bbox_wgs84: (f64, f64, f64, f64),
    output_size: usize,
    bar: &ProgressBar,
) -> Result<Vec<f32>, String> {
    use proj4rs::{Proj, transform::transform};

    let (west, south, east, north) = bbox_wgs84;

    // Each tile is processed on its own rayon thread. It builds a list of
    // (output_pixel_index, sampled_value) pairs which are merged afterwards.
    // Creating Proj inside the closure avoids any Send/Sync concerns.
    let tile_contributions: Vec<Vec<(usize, f32)>> = tiles
        .par_iter()
        .map(|tile| {
            let wgs84 = match Proj::from_proj_string("+proj=longlat +datum=WGS84 +no_defs") {
                Ok(p) => p,
                Err(e) => {
                    error!("[merge] WGS84 proj init: {e}");
                    bar.inc(1);
                    return vec![];
                }
            };

            let is_geographic = matches!(tile.epsg, 4326 | 4258 | 0);
            let native_proj: Option<Proj> = if is_geographic {
                None
            } else {
                match epsg_to_proj4(tile.epsg) {
                    Some(s) => match Proj::from_proj_string(s) {
                        Ok(p) => Some(p),
                        Err(e) => {
                            error!("[merge] proj init EPSG {}: {e}", tile.epsg);
                            bar.inc(1);
                            return vec![];
                        }
                    },
                    None => {
                        error!("[merge] unsupported EPSG {}", tile.epsg);
                        bar.inc(1);
                        return vec![];
                    }
                }
            };

            let gt = &tile.gt;
            let is_nodata =
                |v: f32| v.is_nan() || tile.nodata.map_or(false, |nd| (v - nd).abs() < 1e-3);

            // ── Find tile corners in WGS84 degrees ────────────────────────────
            let tx1 = gt[0] + tile.width as f64 * gt[1];
            let ty1 = gt[3] + tile.height as f64 * gt[5];
            let corners = [(gt[0], gt[3]), (tx1, gt[3]), (gt[0], ty1), (tx1, ty1)];

            let mut tile_w84 = f64::INFINITY;
            let mut tile_e84 = f64::NEG_INFINITY;
            let mut tile_s84 = f64::INFINITY;
            let mut tile_n84 = f64::NEG_INFINITY;

            for &(cx, cy) in &corners {
                let (lon, lat) = if let Some(ref native) = native_proj {
                    let mut pt = (cx, cy);
                    if transform(native, &wgs84, &mut pt).is_err() {
                        continue;
                    }
                    (pt.0.to_degrees(), pt.1.to_degrees())
                } else {
                    (cx, cy)
                };
                tile_w84 = tile_w84.min(lon);
                tile_e84 = tile_e84.max(lon);
                tile_s84 = tile_s84.min(lat);
                tile_n84 = tile_n84.max(lat);
            }

            let span_lon = east - west;
            let span_lat = north - south;
            let ox_start = ((tile_w84 - west) / span_lon * output_size as f64)
                .floor()
                .clamp(0.0, output_size as f64) as usize;
            let ox_end = ((tile_e84 - west) / span_lon * output_size as f64)
                .ceil()
                .clamp(0.0, output_size as f64) as usize;
            let oy_start = ((north - tile_n84) / span_lat * output_size as f64)
                .floor()
                .clamp(0.0, output_size as f64) as usize;
            let oy_end = ((north - tile_s84) / span_lat * output_size as f64)
                .ceil()
                .clamp(0.0, output_size as f64) as usize;

            if ox_start >= ox_end || oy_start >= oy_end {
                bar.inc(1);
                return vec![];
            }

            // ── Bilinear sample every output pixel covered by this tile ───────
            let mut contributions: Vec<(usize, f32)> = Vec::new();

            for oy in oy_start..oy_end {
                for ox in ox_start..ox_end {
                    let idx = oy * output_size + ox;

                    let lon = west + (ox as f64 + 0.5) * span_lon / output_size as f64;
                    let lat = north - (oy as f64 + 0.5) * span_lat / output_size as f64;

                    let (native_x, native_y) = if let Some(ref native) = native_proj {
                        let mut pt = (lon.to_radians(), lat.to_radians());
                        if transform(&wgs84, native, &mut pt).is_err() {
                            continue;
                        }
                        pt
                    } else {
                        (lon, lat)
                    };

                    let px = (native_x - gt[0]) / gt[1];
                    let py = (native_y - gt[3]) / gt[5];

                    if px < 0.0
                        || py < 0.0
                        || px >= tile.width as f64 - 1.0
                        || py >= tile.height as f64 - 1.0
                    {
                        continue;
                    }

                    let x0 = px as usize;
                    let y0 = py as usize;
                    let fx = (px - x0 as f64) as f32;
                    let fy = (py - y0 as f64) as f32;

                    let v00 = tile.pixels[y0 * tile.width + x0];
                    let v10 = tile.pixels[y0 * tile.width + x0 + 1];
                    let v01 = tile.pixels[(y0 + 1) * tile.width + x0];
                    let v11 = tile.pixels[(y0 + 1) * tile.width + x0 + 1];

                    if is_nodata(v00) || is_nodata(v10) || is_nodata(v01) || is_nodata(v11) {
                        continue;
                    }

                    let val = v00 * (1.0 - fx) * (1.0 - fy)
                        + v10 * fx * (1.0 - fy)
                        + v01 * (1.0 - fx) * fy
                        + v11 * fx * fy;
                    contributions.push((idx, val));
                }
            }

            bar.inc(1);
            contributions
        })
        .collect(); // rayon collect() preserves tile order

    // Merge in tile order so the first tile covering a pixel wins.
    let mut output = vec![f32::NAN; output_size * output_size];
    let mut filled = vec![false; output_size * output_size];

    for contributions in tile_contributions {
        for (idx, val) in contributions {
            if !filled[idx] {
                output[idx] = val;
                filled[idx] = true;
            }
        }
    }

    Ok(output)
}

// ─── Disk cache ───────────────────────────────────────────────────────────────
//
// Binary format (all little-endian):
//   [4]  magic  "TERR"
//   [1]  version  1
//   [4]  width  u32
//   [4]  height  u32
//   [width*height*4]  heights  f32[]

fn cache_path(lat: f64, lon: f64, radius_km: f64, output_size: usize) -> std::path::PathBuf {
    // Coordinates rounded to 3 d.p. (~110 m) so minor float drift doesn't bust the cache.
    let filename = format!(
        "{:.3}_{:.3}_{:.1}km_{}px.bin",
        lat, lon, radius_km, output_size
    );
    std::path::PathBuf::from("cache").join(filename)
}

fn save_cache(path: &std::path::Path, data: &TerrainRawData) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("create cache dir: {e}"))?;
    }
    let mut buf = Vec::with_capacity(13 + data.heights.len() * 4);
    buf.extend_from_slice(b"TERR");
    buf.push(1u8);
    buf.extend_from_slice(&(data.width as u32).to_le_bytes());
    buf.extend_from_slice(&(data.height as u32).to_le_bytes());
    for &h in &data.heights {
        buf.extend_from_slice(&h.to_le_bytes());
    }
    std::fs::write(path, &buf).map_err(|e| format!("write cache: {e}"))
}

fn load_cache(path: &std::path::Path) -> Option<TerrainRawData> {
    let buf = std::fs::read(path).ok()?;
    if buf.len() < 13 || &buf[0..4] != b"TERR" || buf[4] != 1 {
        return None;
    }
    let width = u32::from_le_bytes(buf[5..9].try_into().unwrap()) as usize;
    let height = u32::from_le_bytes(buf[9..13].try_into().unwrap()) as usize;
    if buf.len() != 13 + width * height * 4 {
        return None; // truncated or wrong params
    }
    let heights = buf[13..]
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    Some(TerrainRawData {
        heights,
        width,
        height,
    })
}

// ─── Public entry point ───────────────────────────────────────────────────────

pub fn fetch_terrain(lat: f64, lon: f64) -> Result<TerrainRawData, String> {
    let _ = dotenvy::dotenv();
    let config = FetchConfig::from_env()?;

    // ── Cache hit? ────────────────────────────────────────────────────────────
    let path = cache_path(lat, lon, config.radius_km, config.output_size);
    if let Some(cached) = load_cache(&path) {
        info!("[terrain] cache hit — loaded {:?}", path);
        return Ok(cached);
    }

    let agent = build_agent(config.ssl_verify);

    info!("[terrain_fetch] lat={lat}, lon={lon}");

    let token = get_token(&agent, &config)?;
    info!("[terrain_fetch] authenticated");

    let bbox = bbox_from_center(lat, lon, config.radius_km);
    info!(
        "[terrain_fetch] bbox (W,S,E,N): {:.4},{:.4},{:.4},{:.4}",
        bbox.0, bbox.1, bbox.2, bbox.3
    );

    let asset_urls = stac_search(&agent, &config, &token, bbox)?;
    if asset_urls.is_empty() {
        return Err("STAC search returned no raster assets".into());
    }

    // Download + decode all tiles in parallel. ureq::Agent is Send + Sync so
    // it can be shared across rayon threads without cloning.
    let n_urls = asset_urls.len();
    let dl_bar = make_bar(n_urls as u64, "Downloading tiles");
    let tiles: Vec<TileData> = asset_urls
        .par_iter()
        .filter_map(|url| {
            let path = match download_tile(&agent, &token, url) {
                Ok(p) => p,
                Err(e) => {
                    error!("[terrain_fetch] skip {url}: {e}");
                    dl_bar.inc(1);
                    return None;
                }
            };
            let result = read_geotiff(&path);
            let _ = std::fs::remove_file(&path);
            dl_bar.inc(1);
            match result {
                Ok(tile) => Some(tile),
                Err(e) => {
                    error!("[terrain_fetch] skip {url}: {e}");
                    None
                }
            }
        })
        .collect();
    dl_bar.finish_and_clear();

    if tiles.is_empty() {
        return Err("All tile downloads/reads failed".into());
    }

    let merge_bar = make_bar(tiles.len() as u64, "Reprojecting tiles");
    let mut heights = merge_and_reproject(&tiles, bbox, config.output_size, &merge_bar)?;
    merge_bar.finish_and_clear();
    info!(
        "[terrain] {}/{} tiles loaded, coverage: {:.1}%",
        tiles.len(),
        n_urls,
        100.0 * heights.iter().filter(|v| v.is_finite()).count() as f32 / heights.len() as f32
    );

    let min_h = heights
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(f32::INFINITY, f32::min);

    if min_h.is_finite() {
        for h in &mut heights {
            if h.is_finite() {
                *h -= min_h;
            }
        }
        let max_h = heights
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .fold(f32::NEG_INFINITY, f32::max);
        info!("[terrain_fetch] normalised: subtracted min={min_h:.1}m, range 0–{max_h:.1}m");
    }

    let result = TerrainRawData {
        heights,
        width: config.output_size,
        height: config.output_size,
    };

    // ── Save to cache ─────────────────────────────────────────────────────────
    match save_cache(&path, &result) {
        Ok(_) => info!("[terrain] saved cache → {:?}", path),
        Err(e) => warn!("[terrain] cache write failed (non-fatal): {e}"),
    }

    Ok(result)
}
