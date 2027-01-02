//! Ampero II editor records. Section offsets are relative to the data
//! after each (u32 tag, u32 length) header, never to a firmware image.
use base64::{engine::general_purpose::STANDARD, Engine};
use rifflumen::Result;
use serde::Serialize;

pub(crate) const MAX_FILE: usize = 128 * 1024;
pub(crate) const SLOTS: [&str; 12] = [
    "A1", "A2", "A3", "A4", "A5", "A6", "B1", "B2", "B3", "B4", "B5", "B6",
];

#[derive(Clone, Debug, Serialize)]
pub struct Patch {
    pub revision: u32,
    pub header: Vec<u8>,
    pub name: String,
    pub routing: Routing,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mixer: Option<Mixer>,
    pub scenes: Vec<Scene>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Mixer {
    pub levels: [f32; 2],
    pub pans: [f32; 2],
    pub balance: Option<f32>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Routing {
    Serial,
    Parallel,
    /// Positions are boundaries between slots on A, from 0 through 6.
    SplitMix {
        split: usize,
        merge: usize,
    },
}

#[derive(Clone, Debug, Serialize)]
pub struct Scene {
    pub number: u8,
    pub name: String,
    pub level: u16,
    pub tempo: u16,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Block {
    pub slot: &'static str,
    pub id: u32,
    pub enabled: bool,
    pub parameters: [f32; 25],
}

// Only called on fixed-width fields after section length checks.
pub(crate) fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}

fn label(field: &[u8]) -> Result<String> {
    let bytes = field.split(|&v| v == 0).next().unwrap_or_default();
    Ok(std::str::from_utf8(bytes)?.trim().to_owned())
}

fn sections(mut data: &[u8]) -> Result<[&[u8]; 10]> {
    let mut tags = [&[][..]; 10];
    while !data.is_empty() {
        let (header, rest) = data.split_at_checked(8).ok_or("Truncated section header")?;
        let tag = u32_at(header, 0) as usize;
        let size = u32_at(header, 4) as usize;
        if tag >= tags.len() || !tags[tag].is_empty() || size == 0 {
            return Err(format!("Invalid or duplicate section {tag}").into());
        }
        (tags[tag], data) = rest.split_at_checked(size).ok_or("Truncated section")?;
    }
    // Check complete layouts, so a truncated ten-section file cannot
    // masquerade as a valid nine-section export.
    let sizes = tags.map(|t| t.len());
    if !matches!(
        (tags[0], sizes),
        (
            [7, 1, 12, 3, 7, 5],
            [6, 101, 6, 15, 72, 6399, 540, 170, 91, 0]
        ) | (
            [7, 1, 12, 3, 7, 5, 2, 2, 3, 6],
            [10, 101, 6, 15, 72, 6439, 540, 170, 91, 81]
        )
    ) {
        return Err("Unsupported editor header or missing or invalid sections".into());
    }
    Ok(tags)
}

fn route(nodes: &[u8]) -> Result<Routing> {
    // B input, A output and B output determine the topology. A second
    // populated display row by itself says nothing about parallelism.
    match (nodes[2], nodes[4], nodes[6]) {
        (5, 2, 0) => Ok(Routing::Serial),
        (0, 0, 0) => Ok(Routing::Parallel),
        (6, 0, 3) => {
            let split = nodes[456] as usize;
            let merge = nodes[457] as usize;
            if split > merge || merge > 6 {
                return Err(format!("Invalid positions for split {split} and mix {merge}").into());
            }
            Ok(Routing::SplitMix { split, merge })
        }
        other => Err(format!("Unsupported routing nodes (B in, A out, B out) {other:?}").into()),
    }
}

/// Decode a bounded Base64/JSON/LZO1X editor export without opening any paths.
pub fn decode(bytes: &[u8]) -> Result<Patch> {
    if bytes.len() > MAX_FILE {
        return Err("Export exceeds 128 KiB".into());
    }
    let json = STANDARD.decode(bytes.trim_ascii())?;
    let packed: Vec<u8> = serde_json::from_slice(&json)?;
    let raw = lzo::decompress(&packed, 16 * 1024)?;
    let [header, info, _, _, board, data, nodes, _, _, _] = sections(&raw)?;
    patch(header, info, board, data, nodes)
}

pub(crate) fn patch(
    header: &[u8],
    info: &[u8],
    board: &[u8],
    data: &[u8],
    nodes: &[u8],
) -> Result<Patch> {
    let revision = u32_at(info, 0);
    if !matches!(revision, 1 | 2) {
        return Err(format!("Unsupported patch revision {revision}").into());
    }
    let name = label(&info[4..91])?;
    if name.is_empty() || name.chars().any(char::is_control) {
        return Err("Invalid patch name".into());
    }
    // The editor moves indices, leaving IDs, settings and switches in
    // their original storage slots. A duplicate would silently lose a pedal.
    let mut order = board[..12].to_owned();
    order.sort_unstable();
    if !order.into_iter().eq(0..12) {
        return Err("Invalid slot permutation".into());
    }

    // Section 5 holds five banks of 12 × 25 floats each, followed by
    // five switch rows, levels, tempos, presence flags and optional labels.
    let mut scenes = Vec::new();
    for i in 0..5 {
        match data[6080 + i] {
            0 => continue,
            1 => (),
            _ => return Err(format!("Invalid scene {} flag", i + 1).into()),
        }
        let number = i as u8 + 1;
        let mut blocks = Vec::new();
        for (slot, &index) in SLOTS.into_iter().zip(board) {
            let index = index as usize;
            let id = u32_at(board, 24 + 4 * index);
            if id == u32::MAX {
                continue;
            }
            let enabled = match data[6000 + 12 * i + index] {
                0 => false,
                1 => true,
                _ => return Err(format!("Scene {number} {slot}: invalid switch").into()),
            };
            let offset = i * 1200 + index * 100;
            let parameters = std::array::from_fn(|p| f32::from_bits(u32_at(data, offset + p * 4)));
            if parameters.iter().any(|v| !v.is_finite()) {
                return Err(format!("Scene {number} {slot}: non-finite parameter").into());
            }
            blocks.push(Block {
                slot,
                id,
                enabled,
                parameters,
            });
        }
        let word = |at: usize| u16::from_le_bytes([data[at + 2 * i], data[at + 2 * i + 1]]);
        let name = if data.len() == 6439 {
            label(&data[6399 + 8 * i..6399 + 8 * (i + 1)])?
        } else {
            String::new()
        };
        scenes.push(Scene {
            number,
            name,
            level: word(6060),
            tempo: word(6070),
            blocks,
        });
    }
    if scenes.is_empty() {
        return Err("No active scenes".into());
    }
    let routing = route(nodes)?;
    let mixer = if matches!(routing, Routing::SplitMix { .. }) {
        let [a, pa, b, pb, mode, balance] =
            std::array::from_fn(|i| f32::from_bits(u32_at(nodes, 500 + i * 4)));
        if ![a, b, balance].iter().all(|v| (0.0..=100.).contains(v))
            || ![pa, pb].iter().all(|v| v.abs() <= 50.)
            || !matches!(mode, 0.0 | 1.0)
        {
            return Err("Unsupported split mixer values".into());
        }
        Some(Mixer {
            levels: [a, b],
            pans: [pa, pb],
            balance: (mode == 1.).then_some(balance),
        })
    } else {
        None
    };
    Ok(Patch {
        revision,
        header: header.to_vec(),
        name,
        routing,
        mixer,
        scenes,
    })
}
