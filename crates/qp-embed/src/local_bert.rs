//! 纯 Rust 本地 BERT 语义向量推理引擎（`candle-core` + `candle-nn` + `tokenizers`）。
//!
//! 设计特点：
//! - **零网络 / 零 `hf-hub` 依赖**：直接从本地目录 `mmap` 加载 `config.json`、`tokenizer.json`
//!   与 `model.safetensors`，彻底规避国内镜像缺 `ETag` 报错与 `ort-sys` Windows MSVC STL ABI 冲突；
//! - **严格 CLS Pooling + L2 归一化**：与 `BAAI/bge-small-zh-v1.5`（512 维）预训练范式完全一致；
//! - **无锁并发安全**：模型权重只读共享，`embed` / `embed_batch` 可安全跨线程并发执行。

use std::path::Path;

use candle_core::{DType, Device, Tensor};
use candle_nn::{Embedding, LayerNorm, Linear, Module, VarBuilder, embedding, layer_norm, linear};
use serde::Deserialize;
use tokenizers::{Tokenizer, TruncationDirection, TruncationParams, TruncationStrategy};

use crate::{EmbeddingProvider, l2_normalize};

#[derive(Debug, Clone, Deserialize)]
struct BertConfig {
    vocab_size: usize,
    hidden_size: usize,
    num_hidden_layers: usize,
    num_attention_heads: usize,
    intermediate_size: usize,
    max_position_embeddings: usize,
    type_vocab_size: usize,
    layer_norm_eps: f64,
}

fn load_layer_norm(size: usize, eps: f64, vb: VarBuilder) -> candle_core::Result<LayerNorm> {
    if vb.contains_tensor("weight") {
        layer_norm(size, eps, vb)
    } else {
        let weight = vb.get(size, "gamma")?;
        let bias = vb.get(size, "beta")?;
        Ok(LayerNorm::new(weight, bias, eps))
    }
}

struct BertSelfAttention {
    query: Linear,
    key: Linear,
    value: Linear,
    num_heads: usize,
    head_dim: usize,
    scale: f64,
}

impl BertSelfAttention {
    fn load(vb: VarBuilder, cfg: &BertConfig) -> candle_core::Result<Self> {
        let h = cfg.hidden_size;
        let head_dim = h / cfg.num_attention_heads;
        Ok(Self {
            query: linear(h, h, vb.pp("query"))?,
            key: linear(h, h, vb.pp("key"))?,
            value: linear(h, h, vb.pp("value"))?,
            num_heads: cfg.num_attention_heads,
            head_dim,
            scale: 1.0 / (head_dim as f64).sqrt(),
        })
    }

    fn forward(&self, xs: &Tensor, attention_mask: Option<&Tensor>) -> candle_core::Result<Tensor> {
        let (b, seq_len, hidden) = xs.dims3()?;
        let flat = xs.reshape((b * seq_len, hidden))?;

        let q = self
            .query
            .forward(&flat)?
            .reshape((b, seq_len, self.num_heads, self.head_dim))?
            .transpose(1, 2)?
            .contiguous()?;
        let k = self
            .key
            .forward(&flat)?
            .reshape((b, seq_len, self.num_heads, self.head_dim))?
            .transpose(1, 2)?
            .transpose(2, 3)?
            .contiguous()?;
        let v = self
            .value
            .forward(&flat)?
            .reshape((b, seq_len, self.num_heads, self.head_dim))?
            .transpose(1, 2)?
            .contiguous()?;

        let mut scores = q.matmul(&k)?.affine(self.scale, 0.0)?;
        if let Some(mask) = attention_mask {
            scores = scores.broadcast_add(mask)?;
        }
        let probs = candle_nn::ops::softmax_last_dim(&scores)?;
        probs
            .matmul(&v)?
            .transpose(1, 2)?
            .contiguous()?
            .reshape((b, seq_len, hidden))
    }
}

struct BertLayer {
    attention: BertSelfAttention,
    attn_dense: Linear,
    attn_ln: LayerNorm,
    intermediate: Linear,
    output_dense: Linear,
    output_ln: LayerNorm,
}

impl BertLayer {
    fn load(vb: VarBuilder, cfg: &BertConfig) -> candle_core::Result<Self> {
        let h = cfg.hidden_size;
        let inter = cfg.intermediate_size;
        Ok(Self {
            attention: BertSelfAttention::load(vb.pp("attention.self"), cfg)?,
            attn_dense: linear(h, h, vb.pp("attention.output.dense"))?,
            attn_ln: load_layer_norm(h, cfg.layer_norm_eps, vb.pp("attention.output.LayerNorm"))?,
            intermediate: linear(h, inter, vb.pp("intermediate.dense"))?,
            output_dense: linear(inter, h, vb.pp("output.dense"))?,
            output_ln: load_layer_norm(h, cfg.layer_norm_eps, vb.pp("output.LayerNorm"))?,
        })
    }

    fn forward(&self, xs: &Tensor, attention_mask: Option<&Tensor>) -> candle_core::Result<Tensor> {
        let (b, seq_len, h) = xs.dims3()?;
        let attn_out = self.attention.forward(xs, attention_mask)?;
        let attn_proj = self
            .attn_dense
            .forward(&attn_out.reshape((b * seq_len, h))?)?
            .reshape((b, seq_len, h))?;
        let residual1 = (attn_proj + xs)?;
        let normed1 = self.attn_ln.forward(&residual1)?;

        let inter = self
            .intermediate
            .forward(&normed1.reshape((b * seq_len, h))?)?
            .gelu()?;
        let mlp_out = self
            .output_dense
            .forward(&inter)?
            .reshape((b, seq_len, h))?;
        let residual2 = (mlp_out + normed1)?;
        self.output_ln.forward(&residual2)
    }
}

/// 纯 Rust 离线 BERT 语义嵌入模型（基于 `candle` CPU + `mmap` `safetensors`）。
pub struct LocalBertEmbedder {
    model_id: String,
    hidden_size: usize,
    word_embeddings: Embedding,
    position_embeddings: Embedding,
    token_type_embeddings: Embedding,
    embeddings_ln: LayerNorm,
    layers: Vec<BertLayer>,
    tokenizer: Tokenizer,
    pad_id: u32,
    batch_size: usize,
}

impl LocalBertEmbedder {
    /// 从本地模型目录加载 `config.json`、`tokenizer.json` 与 `model.safetensors`。
    pub fn from_dir(dir: &Path, model_id: impl Into<String>) -> Result<Self, String> {
        let cfg_path = dir.join("config.json");
        let tok_path = dir.join("tokenizer.json");
        let weights_path = dir.join("model.safetensors");

        for (label, path) in [
            ("config.json", &cfg_path),
            ("tokenizer.json", &tok_path),
            ("model.safetensors", &weights_path),
        ] {
            if !path.is_file() {
                return Err(format!(
                    "本地语义模型缺少必要文件 {label}: {}",
                    path.display()
                ));
            }
        }

        let cfg_bytes =
            std::fs::read(&cfg_path).map_err(|e| format!("读取模型 config.json 失败: {e}"))?;
        let cfg: BertConfig = serde_json::from_slice(&cfg_bytes)
            .map_err(|e| format!("解析模型 config.json 失败: {e}"))?;

        let mut tokenizer = Tokenizer::from_file(&tok_path)
            .map_err(|e| format!("加载 tokenizer.json 失败: {e}"))?;
        let pad_id = tokenizer.token_to_id("[PAD]").unwrap_or(0);
        tokenizer.with_padding(None);
        let max_len = cfg.max_position_embeddings.min(512);
        tokenizer
            .with_truncation(Some(TruncationParams {
                max_length: max_len,
                strategy: TruncationStrategy::LongestFirst,
                stride: 0,
                direction: TruncationDirection::Right,
            }))
            .map_err(|e| format!("配置分词截断参数失败: {e}"))?;

        let device = Device::Cpu;
        let vb = unsafe {
            VarBuilder::from_mmaped_safetensors(&[weights_path], DType::F32, &device)
                .map_err(|e| format!("加载 model.safetensors 失败: {e}"))?
        };

        let root_vb = if vb.contains_tensor("bert.embeddings.word_embeddings.weight") {
            vb.pp("bert")
        } else {
            vb
        };

        let h = cfg.hidden_size;
        let word_embeddings =
            embedding(cfg.vocab_size, h, root_vb.pp("embeddings.word_embeddings"))
                .map_err(|e| format!("加载词嵌入权重失败: {e}"))?;
        let position_embeddings = embedding(
            cfg.max_position_embeddings,
            h,
            root_vb.pp("embeddings.position_embeddings"),
        )
        .map_err(|e| format!("加载位置嵌入权重失败: {e}"))?;
        let token_type_embeddings = embedding(
            cfg.type_vocab_size,
            h,
            root_vb.pp("embeddings.token_type_embeddings"),
        )
        .map_err(|e| format!("加载句段嵌入权重失败: {e}"))?;
        let embeddings_ln =
            load_layer_norm(h, cfg.layer_norm_eps, root_vb.pp("embeddings.LayerNorm"))
                .map_err(|e| format!("加载嵌入层 LayerNorm 失败: {e}"))?;

        let mut layers = Vec::with_capacity(cfg.num_hidden_layers);
        for i in 0..cfg.num_hidden_layers {
            let layer = BertLayer::load(root_vb.pp(format!("encoder.layer.{i}")), &cfg)
                .map_err(|e| format!("加载第 {i} 层 Transformer 权重失败: {e}"))?;
            layers.push(layer);
        }

        Ok(Self {
            model_id: model_id.into(),
            hidden_size: h,
            word_embeddings,
            position_embeddings,
            token_type_embeddings,
            embeddings_ln,
            layers,
            tokenizer,
            pad_id,
            batch_size: 16,
        })
    }

    pub fn with_batch_size(mut self, batch_size: usize) -> Self {
        self.batch_size = batch_size.max(1);
        self
    }

    fn forward_chunk(&self, token_lists: &[&[u32]]) -> candle_core::Result<Vec<Vec<f32>>> {
        let device = self.word_embeddings.embeddings().device();
        let batch = token_lists.len();
        let seq_len = token_lists
            .iter()
            .map(|ids| ids.len())
            .max()
            .unwrap_or(0)
            .max(1);

        let mut flat_ids = Vec::with_capacity(batch * seq_len);
        let mut flat_mask = Vec::with_capacity(batch * seq_len);
        let mut has_padding = false;

        for ids in token_lists {
            let len = ids.len().min(seq_len);
            flat_ids.extend_from_slice(&ids[..len]);
            flat_mask.resize(flat_mask.len() + len, 0.0_f32);
            if len < seq_len {
                has_padding = true;
                let pad_count = seq_len - len;
                flat_ids.resize(flat_ids.len() + pad_count, self.pad_id);
                flat_mask.resize(flat_mask.len() + pad_count, -10_000.0_f32);
            }
        }

        let input_ids = Tensor::from_vec(flat_ids, (batch, seq_len), device)?;
        let pos_ids = Tensor::arange(0_u32, seq_len as u32, device)?
            .unsqueeze(0)?
            .broadcast_as((batch, seq_len))?;
        let type_ids = Tensor::zeros((batch, seq_len), DType::U32, device)?;

        let word_emb = self.word_embeddings.forward(&input_ids)?;
        let pos_emb = self.position_embeddings.forward(&pos_ids)?;
        let type_emb = self.token_type_embeddings.forward(&type_ids)?;
        let mut hidden = self
            .embeddings_ln
            .forward(&((word_emb + pos_emb)? + type_emb)?)?;

        let attn_mask = if has_padding {
            Some(Tensor::from_vec(flat_mask, (batch, 1, 1, seq_len), device)?)
        } else {
            None
        };

        for layer in &self.layers {
            hidden = layer.forward(&hidden, attn_mask.as_ref())?;
        }

        // CLS pooling: hidden[:, 0, :] -> (batch, hidden_size)
        let cls = hidden.narrow(1, 0, 1)?.squeeze(1)?;
        let mut rows = cls.to_vec2::<f32>()?;
        for row in &mut rows {
            l2_normalize(row);
        }
        Ok(rows)
    }

    pub fn try_embed_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, String> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let encodings = self
            .tokenizer
            .encode_batch(texts.to_vec(), true)
            .map_err(|e| format!("分词失败: {e}"))?;

        // 按序列长度排序分桶，避免超短题被长题过多 padding 拖慢推理
        let mut order: Vec<usize> = (0..encodings.len()).collect();
        order.sort_by_key(|&idx| encodings[idx].get_ids().len());

        let mut results: Vec<Vec<f32>> = vec![Vec::new(); encodings.len()];
        for chunk in order.chunks(self.batch_size) {
            let slices: Vec<&[u32]> = chunk.iter().map(|&idx| encodings[idx].get_ids()).collect();
            let vecs = self
                .forward_chunk(&slices)
                .map_err(|e| format!("本地 BERT 推理失败: {e}"))?;
            for (&orig_idx, vec) in chunk.iter().zip(vecs) {
                results[orig_idx] = vec;
            }
        }
        Ok(results)
    }
}

impl EmbeddingProvider for LocalBertEmbedder {
    fn model_id(&self) -> &str {
        &self.model_id
    }

    fn dimension(&self) -> usize {
        self.hidden_size
    }

    fn embed(&self, text: &str) -> Vec<f32> {
        self.try_embed_batch(&[text])
            .ok()
            .and_then(|mut v| v.pop())
            .unwrap_or_else(|| vec![0.0_f32; self.hidden_size])
    }

    fn embed_batch(&self, texts: &[&str]) -> Vec<Vec<f32>> {
        self.try_embed_batch(texts)
            .unwrap_or_else(|_| vec![vec![0.0_f32; self.hidden_size]; texts.len()])
    }
}
