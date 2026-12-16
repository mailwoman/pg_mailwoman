// SPDX-FileCopyrightText: Teffen Ellis and Mailwoman contributors
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Commercial

//! Synthetic 1-layer `MWN1` weights + `model-card.json` fixture generator for tests and CI.
//!
//! Produces a tiny valid model matching Mailwoman's `v9.4.0` external interface without needing
//! the 22 MB production `model.mwn1` file on disk.

use std::path::Path;

use neural_infer::format::{
    DType, FORMAT_VERSION, HEADER_AND_CONFIG_BYTES, MAGIC, MAX_BYTE_CONVS, NUM_CHANNELS,
    TENSOR_ENTRY_BYTES, flags, tensor_id,
};

/// Model version stamped into the synthetic `model-card.json`.
pub const SYNTHETIC_MODEL_VERSION: &str = "0.0.0-synthetic";

struct SyntheticTensor {
    id: u32,
    index: u32,
    dtype: DType,
    scale: f32,
    zero_point: i32,
    dims: [u32; 3],
    bytes: Vec<u8>,
}

fn f32_bytes(vals: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vals.len() * 4);
    for &v in vals {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn align16(n: usize) -> usize {
    (n + 15) & !15
}

/// Builds a compact, valid 1-layer `MWN1` binary with the exact `v9.4.0` interface:
/// 7 soft-feed channels `[11, 5, 2, 1, 2, 5, 2]`, 49 BIO labels, 9 locales, 58 address systems,
/// 6 outcomes, `LOCALE_HINT`, and `OUTCOME_HINT`.
pub fn build_synthetic_mwn1() -> Vec<u8> {
    let hidden = 16usize;
    let num_layers = 1usize;
    let num_heads = 2usize;
    let inter = 32usize;
    let max_seq_len = 128usize;
    let byte_vocab_size = 257usize;
    let byte_embed_dim = 8usize;
    let byte_window = 32usize;
    let byte_pad_id = 256u32;
    let byte_conv_kernels = [1usize, 3];
    let byte_conv_out = [8usize, 8];
    let stem_w = 16usize;
    let channel_dims: [usize; NUM_CHANNELS] = [11, 5, 2, 1, 2, 5, 2];
    let num_address_systems = 58usize;
    let num_locales = 9usize;
    let num_outcomes = 6usize;
    let num_outcome_hints = 6usize;
    let num_labels = 49usize;
    let model_flags = flags::LOCALE_HEAD
        | flags::ADDRESS_SYSTEM_HEAD
        | flags::OUTCOME_HEAD
        | flags::LOCALE_HINT
        | flags::OUTCOME_HINT;

    fn push_u8(tensors: &mut Vec<SyntheticTensor>, id: u32, index: u32, elems: usize, fill: u8) {
        tensors.push(SyntheticTensor {
            id,
            index,
            dtype: DType::U8,
            scale: 0.01,
            zero_point: 128,
            dims: [elems as u32, 0, 0],
            bytes: vec![fill; elems],
        });
    }
    fn push_i8(tensors: &mut Vec<SyntheticTensor>, id: u32, index: u32, elems: usize, fill: i8) {
        tensors.push(SyntheticTensor {
            id,
            index,
            dtype: DType::I8,
            scale: 0.01,
            zero_point: 0,
            dims: [elems as u32, 0, 0],
            bytes: vec![fill as u8; elems],
        });
    }
    fn push_f32(tensors: &mut Vec<SyntheticTensor>, id: u32, index: u32, vals: Vec<f32>) {
        let len = vals.len() as u32;
        tensors.push(SyntheticTensor {
            id,
            index,
            dtype: DType::F32,
            scale: 1.0,
            zero_point: 0,
            dims: [len, 0, 0],
            bytes: f32_bytes(&vals),
        });
    }

    let mut tensors: Vec<SyntheticTensor> = Vec::new();
    let t = &mut tensors;

    push_u8(
        t,
        tensor_id::BYTE_EMBEDDINGS_WEIGHT,
        0,
        byte_vocab_size * byte_embed_dim,
        129,
    );
    for i in 0..2 {
        push_i8(
            t,
            tensor_id::BYTE_CONV_WEIGHT,
            i as u32,
            byte_conv_out[i] * byte_conv_kernels[i] * byte_embed_dim,
            1,
        );
        push_f32(
            t,
            tensor_id::BYTE_CONV_BIAS,
            i as u32,
            vec![0.0; byte_conv_out[i]],
        );
    }
    push_i8(t, tensor_id::BYTE_PROJ_WEIGHT, 0, hidden * stem_w, 1);
    push_f32(t, tensor_id::BYTE_PROJ_BIAS, 0, vec![0.0; hidden]);

    for (c, &dim) in channel_dims.iter().enumerate() {
        push_i8(t, tensor_id::CHANNEL_PROJ_WEIGHT, c as u32, hidden * dim, 1);
        push_f32(t, tensor_id::CHANNEL_PROJ_BIAS, c as u32, vec![0.0; hidden]);
        push_f32(t, tensor_id::CHANNEL_CUE, c as u32, vec![0.05; hidden]);
    }

    push_f32(t, tensor_id::INPUT_LN_WEIGHT, 0, vec![1.0; hidden]);
    push_f32(t, tensor_id::INPUT_LN_BIAS, 0, vec![0.0; hidden]);
    push_u8(
        t,
        tensor_id::LOCALE_HINT_EMBEDDING,
        0,
        (num_address_systems + 1) * hidden,
        128,
    );
    push_u8(
        t,
        tensor_id::OUTCOME_HINT_EMBEDDING,
        0,
        (num_outcome_hints + 1) * hidden,
        128,
    );

    // 1 transformer block.
    push_f32(t, tensor_id::BLOCK_LN1_WEIGHT, 0, vec![1.0; hidden]);
    push_f32(t, tensor_id::BLOCK_LN1_BIAS, 0, vec![0.0; hidden]);
    push_i8(
        t,
        tensor_id::BLOCK_ATTN_IN_PROJ_WEIGHT,
        0,
        3 * hidden * hidden,
        0,
    );
    push_f32(
        t,
        tensor_id::BLOCK_ATTN_IN_PROJ_BIAS,
        0,
        vec![0.0; 3 * hidden],
    );
    push_i8(
        t,
        tensor_id::BLOCK_ATTN_OUT_PROJ_WEIGHT,
        0,
        hidden * hidden,
        0,
    );
    push_f32(t, tensor_id::BLOCK_ATTN_OUT_PROJ_BIAS, 0, vec![0.0; hidden]);
    push_f32(t, tensor_id::BLOCK_LN2_WEIGHT, 0, vec![1.0; hidden]);
    push_f32(t, tensor_id::BLOCK_LN2_BIAS, 0, vec![0.0; hidden]);
    push_i8(t, tensor_id::BLOCK_FF0_WEIGHT, 0, inter * hidden, 0);
    push_f32(t, tensor_id::BLOCK_FF0_BIAS, 0, vec![0.0; inter]);
    push_i8(t, tensor_id::BLOCK_FF3_WEIGHT, 0, hidden * inter, 0);
    push_f32(t, tensor_id::BLOCK_FF3_BIAS, 0, vec![0.0; hidden]);

    push_f32(t, tensor_id::FINAL_LN_WEIGHT, 0, vec![1.0; hidden]);
    push_f32(t, tensor_id::FINAL_LN_BIAS, 0, vec![0.0; hidden]);

    push_i8(
        t,
        tensor_id::ADDRESS_SYSTEM_HEAD_WEIGHT,
        0,
        num_address_systems * hidden,
        0,
    );
    push_f32(
        t,
        tensor_id::ADDRESS_SYSTEM_HEAD_BIAS,
        0,
        vec![0.0; num_address_systems],
    );

    push_i8(
        t,
        tensor_id::OUTCOME_HEAD_WEIGHT,
        0,
        num_outcomes * hidden,
        0,
    );
    let mut outcome_bias = vec![0.0_f32; num_outcomes];
    outcome_bias[0] = 3.0; // Favor "address"
    push_f32(t, tensor_id::OUTCOME_HEAD_BIAS, 0, outcome_bias);

    push_i8(t, tensor_id::LOCALE_HEAD_WEIGHT, 0, num_locales * hidden, 0);
    let mut locale_bias = vec![0.0_f32; num_locales];
    locale_bias[0] = 6.0; // Favor "US"
    push_f32(t, tensor_id::LOCALE_HEAD_BIAS, 0, locale_bias);

    push_i8(t, tensor_id::LOCALE_FILM_WEIGHT, 0, 2 * hidden * hidden, 0);
    push_f32(t, tensor_id::LOCALE_FILM_BIAS, 0, vec![0.0; 2 * hidden]);

    // Bias `B-street` (index 17) and `I-street` (index 18) high so Viterbi deterministically
    // emits a street span.
    push_i8(t, tensor_id::CLASSIFIER_WEIGHT, 0, num_labels * hidden, 0);
    let mut cls_bias = vec![0.0_f32; num_labels];
    cls_bias[17] = 8.0;
    cls_bias[18] = 7.5;
    push_f32(t, tensor_id::CLASSIFIER_BIAS, 0, cls_bias);

    let header_bytes = align16(HEADER_AND_CONFIG_BYTES + tensors.len() * TENSOR_ENTRY_BYTES);
    let mut offsets = Vec::with_capacity(tensors.len());
    let mut cursor = header_bytes;
    for tensor in &tensors {
        offsets.push(cursor);
        cursor = align16(cursor + tensor.bytes.len());
    }

    let mut buf = vec![0u8; cursor];
    buf[0..4].copy_from_slice(&MAGIC);
    buf[4..8].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
    buf[8..12].copy_from_slice(&model_flags.to_le_bytes());
    buf[12..16].copy_from_slice(&(header_bytes as u32).to_le_bytes());

    let mut write_w = |idx: usize, val: u32| {
        let off = 16 + idx * 4;
        buf[off..off + 4].copy_from_slice(&val.to_le_bytes());
    };
    write_w(0, hidden as u32);
    write_w(1, num_layers as u32);
    write_w(2, num_heads as u32);
    write_w(3, inter as u32);
    write_w(4, max_seq_len as u32);
    write_w(5, byte_vocab_size as u32);
    write_w(6, byte_embed_dim as u32);
    write_w(7, byte_window as u32);
    write_w(8, byte_pad_id);
    write_w(9, 2);
    for i in 0..MAX_BYTE_CONVS {
        write_w(10 + i, *byte_conv_kernels.get(i).unwrap_or(&0) as u32);
        write_w(18 + i, *byte_conv_out.get(i).unwrap_or(&0) as u32);
    }
    for (i, &dim) in channel_dims.iter().enumerate() {
        write_w(26 + i, dim as u32);
    }
    write_w(33, 0.5_f32.to_bits());
    write_w(34, 0);
    write_w(35, 0);
    write_w(36, 0);
    write_w(37, 0);
    write_w(38, 0);
    write_w(39, num_address_systems as u32);
    write_w(40, num_locales as u32);
    write_w(41, num_outcomes as u32);
    write_w(42, num_outcome_hints as u32);
    write_w(43, num_labels as u32);
    write_w(44, 0);
    write_w(45, 0);
    write_w(46, 0);
    write_w(47, 1e-5_f32.to_bits());
    write_w(48, tensors.len() as u32);

    for (i, (tensor, &off)) in tensors.iter().zip(offsets.iter()).enumerate() {
        let base = HEADER_AND_CONFIG_BYTES + i * TENSOR_ENTRY_BYTES;
        buf[base..base + 4].copy_from_slice(&tensor.id.to_le_bytes());
        buf[base + 4..base + 8].copy_from_slice(&tensor.index.to_le_bytes());
        buf[base + 8..base + 12].copy_from_slice(&(tensor.dtype as u32).to_le_bytes());
        buf[base + 12..base + 16].copy_from_slice(&tensor.scale.to_le_bytes());
        buf[base + 16..base + 20].copy_from_slice(&tensor.zero_point.to_le_bytes());
        buf[base + 20..base + 24].copy_from_slice(&tensor.dims[0].to_le_bytes());
        buf[base + 24..base + 28].copy_from_slice(&tensor.dims[1].to_le_bytes());
        buf[base + 28..base + 32].copy_from_slice(&tensor.dims[2].to_le_bytes());
        buf[base + 32..base + 40].copy_from_slice(&(off as u64).to_le_bytes());
        buf[base + 40..base + 48].copy_from_slice(&(tensor.bytes.len() as u64).to_le_bytes());
        buf[off..off + tensor.bytes.len()].copy_from_slice(&tensor.bytes);
    }

    buf
}

/// Returns a minimal valid `model-card.json` matching [`build_synthetic_mwn1`].
pub fn build_synthetic_model_card_json() -> String {
    serde_json::json!({
        "name": "pg-mailwoman-synthetic",
        "version": SYNTHETIC_MODEL_VERSION,
        "encoder": "byte-stem",
        "byte_window": 32,
        "max_length": 128,
        "address_systems": {
            "count": 58,
            "no_hint": 58,
            "members": {
                "US/local": 0,
                "FR/local": 1,
                "DE/local": 2,
                "GB/local": 4
            }
        },
        "outcomes": {
            "hint_classes": ["address", "place", "postal", "natural", "venue", "transit"],
            "head_classes": ["address", "place", "postal", "natural", "venue", "transit"],
            "hint_mode": "parent"
        },
        "requires": {
            "anchor": { "required": false, "span_mode": "postal" },
            "gazetteer": { "required": false },
            "country": { "required": false },
            "street_type": { "required": false },
            "locality_surface": { "required": false },
            "code_unit": { "required": true },
            "route": { "required": true },
            "outcome_hint": { "required": true }
        },
        "labels": [
            "O",
            "B-country", "I-country",
            "B-region", "I-region",
            "B-locality", "I-locality",
            "B-dependent_locality", "I-dependent_locality",
            "B-postcode", "I-postcode",
            "B-subregion", "I-subregion",
            "B-cedex", "I-cedex",
            "B-venue", "I-venue",
            "B-street", "I-street",
            "B-house_number", "I-house_number",
            "B-street_prefix", "I-street_prefix",
            "B-street_suffix", "I-street_suffix",
            "B-unit", "I-unit",
            "B-po_box", "I-po_box",
            "B-intersection_a", "I-intersection_a",
            "B-intersection_b", "I-intersection_b",
            "B-prefecture", "I-prefecture",
            "B-municipality", "I-municipality",
            "B-district", "I-district",
            "B-block", "I-block",
            "B-sub_block", "I-sub_block",
            "B-building_number", "I-building_number",
            "B-building_name", "I-building_name",
            "B-locality_unit", "I-locality_unit"
        ]
    })
    .to_string()
}

/// Writes `model.mwn1` and `model-card.json` into `dir`, creating `dir` if needed.
pub fn write_synthetic_model_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("model.mwn1"), build_synthetic_mwn1())?;
    std::fs::write(
        dir.join("model-card.json"),
        build_synthetic_model_card_json(),
    )?;
    Ok(())
}
