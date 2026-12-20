//! 纯 Rust 轻量 ZIP 读写器（仅依赖已锁定 `flate2` 与 `crc32fast`），用于 `.docx` / `.xlsx` / `.apkg`。

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicUsize, Ordering};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;

const EOCD_SIG: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
const CENTRAL_DIR_SIG: u32 = 0x0201_4b50;
const LOCAL_HEADER_SIG: u32 = 0x0403_4b50;
const MAX_ENTRY_UNCOMPRESSED_BYTES: usize = 32 * 1024 * 1024;
const MAX_ARCHIVE_UNCOMPRESSED_BYTES: usize = 128 * 1024 * 1024;
const MAX_ZIP_ENTRIES: usize = 10_000;

#[derive(Debug, Clone)]
struct ZipEntryMeta {
    compression: u16,
    compressed_size: usize,
    uncompressed_size: usize,
    local_header_offset: usize,
}

/// 内存态只读 ZIP 归档（带单条目与整包累计解压上限防 Zip Bomb）。
pub struct ZipArchive<'a> {
    data: &'a [u8],
    entries: HashMap<String, ZipEntryMeta>,
    total_read_bytes: AtomicUsize,
}

impl<'a> ZipArchive<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, String> {
        if data.len() < 22 {
            return Err("ZIP 文件过小或格式无效".into());
        }
        let search_start = data.len().saturating_sub(22 + 65_535);
        let eocd_pos = (search_start..=data.len() - 22)
            .rev()
            .find(|&pos| data[pos..pos + 4] == EOCD_SIG)
            .ok_or_else(|| "未找到 ZIP 结尾目录记录（EOCD）".to_string())?;

        let entry_count = u16_le(data, eocd_pos + 10) as usize;
        if entry_count > MAX_ZIP_ENTRIES {
            return Err(format!("ZIP 条目数量超过安全上限 ({MAX_ZIP_ENTRIES})"));
        }
        let cd_size = u32_le(data, eocd_pos + 12) as usize;
        let cd_offset = u32_le(data, eocd_pos + 16) as usize;
        if cd_offset.saturating_add(cd_size) > data.len() {
            return Err("ZIP 中央目录越界".into());
        }

        let mut entries = HashMap::with_capacity(entry_count);
        let mut cursor = cd_offset;
        let mut declared_total: usize = 0;
        for _ in 0..entry_count {
            if cursor.saturating_add(46) > data.len() || u32_le(data, cursor) != CENTRAL_DIR_SIG {
                return Err("ZIP 中央目录头损坏".into());
            }
            let compression = u16_le(data, cursor + 10);
            let compressed_size = u32_le(data, cursor + 20) as usize;
            let uncompressed_size = u32_le(data, cursor + 24) as usize;
            declared_total = declared_total.saturating_add(uncompressed_size);
            if declared_total > MAX_ARCHIVE_UNCOMPRESSED_BYTES {
                return Err("ZIP 整包声明解压体积超过安全上限".into());
            }
            let name_len = u16_le(data, cursor + 28) as usize;
            let extra_len = u16_le(data, cursor + 30) as usize;
            let comment_len = u16_le(data, cursor + 32) as usize;
            let local_header_offset = u32_le(data, cursor + 42) as usize;

            let name_start = cursor.saturating_add(46);
            let name_end = name_start.saturating_add(name_len);
            if name_end > data.len() {
                return Err("ZIP 文件名越界".into());
            }
            let name = String::from_utf8_lossy(&data[name_start..name_end]).to_string();
            entries.insert(
                name,
                ZipEntryMeta {
                    compression,
                    compressed_size,
                    uncompressed_size,
                    local_header_offset,
                },
            );
            cursor = name_end
                .saturating_add(extra_len)
                .saturating_add(comment_len);
        }

        Ok(Self {
            data,
            entries,
            total_read_bytes: AtomicUsize::new(0),
        })
    }

    fn record_decompressed_bytes(&self, bytes: usize) -> Result<(), String> {
        let prev = self.total_read_bytes.load(Ordering::Relaxed);
        let next = prev.saturating_add(bytes);
        if next > MAX_ARCHIVE_UNCOMPRESSED_BYTES {
            return Err("ZIP 整包累计解压体积超过安全上限".into());
        }
        self.total_read_bytes.store(next, Ordering::Relaxed);
        Ok(())
    }

    pub fn read_entry(&self, name: &str) -> Result<Vec<u8>, String> {
        let Some(meta) = self.entries.get(name) else {
            return Err(format!("ZIP 中不存在条目: {name}"));
        };
        if meta.uncompressed_size > MAX_ENTRY_UNCOMPRESSED_BYTES {
            return Err(format!("ZIP 条目 {name} 解压体积超过安全上限"));
        }
        let lh = meta.local_header_offset;
        if lh.saturating_add(30) > self.data.len() || u32_le(self.data, lh) != LOCAL_HEADER_SIG {
            return Err(format!("ZIP 本地文件头损坏: {name}"));
        }
        let name_len = u16_le(self.data, lh + 26) as usize;
        let extra_len = u16_le(self.data, lh + 28) as usize;
        let payload_start = lh
            .saturating_add(30)
            .saturating_add(name_len)
            .saturating_add(extra_len);
        let payload_end = payload_start.saturating_add(meta.compressed_size);
        if payload_end > self.data.len() {
            return Err(format!("ZIP 条目数据越界: {name}"));
        }
        let slice = &self.data[payload_start..payload_end];

        let remaining_budget = MAX_ARCHIVE_UNCOMPRESSED_BYTES
            .saturating_sub(self.total_read_bytes.load(Ordering::Relaxed));
        let entry_cap = MAX_ENTRY_UNCOMPRESSED_BYTES.min(remaining_budget);

        match meta.compression {
            0 => {
                if slice.len() > entry_cap {
                    return Err(format!("ZIP 条目 {name} 实际解压大小超过安全上限"));
                }
                self.record_decompressed_bytes(slice.len())?;
                Ok(slice.to_vec())
            }
            8 => {
                let mut decoder = DeflateDecoder::new(slice);
                let mut out = Vec::with_capacity(meta.uncompressed_size.min(1024 * 1024));
                let mut limited = decoder.by_ref().take((entry_cap + 1) as u64);
                limited
                    .read_to_end(&mut out)
                    .map_err(|e| format!("Deflate 解压 {name} 失败: {e}"))?;
                if out.len() > entry_cap {
                    return Err(format!("ZIP 条目 {name} 实际解压大小超限"));
                }
                self.record_decompressed_bytes(out.len())?;
                Ok(out)
            }
            other => Err(format!("不支持的 ZIP 压缩算法 ({other}): {name}")),
        }
    }

    pub fn read_entry_utf8(&self, name: &str) -> Result<String, String> {
        let bytes = self.read_entry(name)?;
        String::from_utf8(bytes).map_err(|e| format!("条目 {name} 非有效 UTF-8: {e}"))
    }

    pub fn has_entry(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    pub fn entry_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.entries.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }
}

/// 将内存文件集合打包为标准 Deflate ZIP 字节流。
pub fn write_zip_bytes(entries: &[(&str, &[u8])]) -> Result<Vec<u8>, String> {
    let mut out = Vec::<u8>::with_capacity(4096);
    let mut central_dir = Vec::<u8>::with_capacity(512);

    for &(name, raw) in entries {
        let local_offset = out.len() as u32;
        let crc = crc32fast::hash(raw);
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder
            .write_all(raw)
            .map_err(|e| format!("压缩 {name} 失败: {e}"))?;
        let compressed = encoder
            .finish()
            .map_err(|e| format!("完成压缩 {name} 失败: {e}"))?;

        let name_bytes = name.as_bytes();
        let name_len = name_bytes.len() as u16;
        let comp_len = compressed.len() as u32;
        let uncomp_len = raw.len() as u32;

        // Local File Header
        out.extend_from_slice(&LOCAL_HEADER_SIG.to_le_bytes());
        out.extend_from_slice(&20_u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0x0800_u16.to_le_bytes()); // UTF-8 flag
        out.extend_from_slice(&8_u16.to_le_bytes()); // Deflate
        out.extend_from_slice(&0_u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0_u16.to_le_bytes()); // mod date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&comp_len.to_le_bytes());
        out.extend_from_slice(&uncomp_len.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&compressed);

        // Central Directory File Header
        central_dir.extend_from_slice(&CENTRAL_DIR_SIG.to_le_bytes());
        central_dir.extend_from_slice(&20_u16.to_le_bytes()); // version made by
        central_dir.extend_from_slice(&20_u16.to_le_bytes()); // version needed
        central_dir.extend_from_slice(&0x0800_u16.to_le_bytes()); // UTF-8 flag
        central_dir.extend_from_slice(&8_u16.to_le_bytes()); // Deflate
        central_dir.extend_from_slice(&0_u16.to_le_bytes());
        central_dir.extend_from_slice(&0_u16.to_le_bytes());
        central_dir.extend_from_slice(&crc.to_le_bytes());
        central_dir.extend_from_slice(&comp_len.to_le_bytes());
        central_dir.extend_from_slice(&uncomp_len.to_le_bytes());
        central_dir.extend_from_slice(&name_len.to_le_bytes());
        central_dir.extend_from_slice(&0_u16.to_le_bytes()); // extra
        central_dir.extend_from_slice(&0_u16.to_le_bytes()); // comment
        central_dir.extend_from_slice(&0_u16.to_le_bytes()); // disk start
        central_dir.extend_from_slice(&0_u16.to_le_bytes()); // internal attrs
        central_dir.extend_from_slice(&0_u32.to_le_bytes()); // external attrs
        central_dir.extend_from_slice(&local_offset.to_le_bytes());
        central_dir.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central_dir.len() as u32;
    out.extend_from_slice(&central_dir);

    let count = entries.len() as u16;
    out.extend_from_slice(&EOCD_SIG);
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes()); // comment len

    Ok(out)
}

fn u16_le(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([data[offset], data[offset + 1]])
}

fn u32_le(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zip_write_and_read_roundtrip_preserves_utf8_and_binary() {
        let payload = "你好 QuestPilot 题库数据 12345".repeat(20);
        let bytes = write_zip_bytes(&[("hello.txt", payload.as_bytes()), ("media", b"{}")])
            .expect("写入 ZIP 失败");
        let archive = ZipArchive::parse(&bytes).expect("解析 ZIP 失败");
        assert!(archive.has_entry("hello.txt"));
        assert_eq!(archive.read_entry_utf8("hello.txt").unwrap(), payload);
        assert_eq!(archive.read_entry_utf8("media").unwrap(), "{}");
    }

    #[test]
    fn rejects_archive_exceeding_cumulative_decompressed_budget() {
        let mut bytes = write_zip_bytes(&[
            ("a.bin", b"1"),
            ("b.bin", b"2"),
            ("c.bin", b"3"),
            ("d.bin", b"4"),
            ("e.bin", b"5"),
        ])
        .expect("写入 ZIP 失败");
        // 将中央目录中每个条目的声明解压体积改为 30 MB（合计 150 MB > 128 MB 整包上限）
        let inflated = (30_u32 * 1024 * 1024).to_le_bytes();
        let mut pos = 0;
        while pos + 46 <= bytes.len() {
            if u32_le(&bytes, pos) == CENTRAL_DIR_SIG {
                bytes[pos + 24..pos + 28].copy_from_slice(&inflated);
                let name_len = u16_le(&bytes, pos + 28) as usize;
                let extra_len = u16_le(&bytes, pos + 30) as usize;
                let comment_len = u16_le(&bytes, pos + 32) as usize;
                pos += 46 + name_len + extra_len + comment_len;
            } else {
                pos += 1;
            }
        }
        let err = match ZipArchive::parse(&bytes) {
            Ok(_) => panic!("超过整包累计上限应拒绝解析"),
            Err(err) => err,
        };
        assert!(err.contains("整包"));
    }
}
