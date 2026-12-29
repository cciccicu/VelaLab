//! Vela image blocks and LVGL 9 share the same 7-bit run packets.
//! Vela adds a size header. LVGL 8 I8 has a separate literal policy.
use anyhow::{Context, Result, ensure};

pub fn append(
    result: &mut Vec<u8>,
    data: &[u8],
    stride: usize,
    group_literals: bool,
) -> Result<()> {
    ensure!(
        stride > 0 && data.len().is_multiple_of(stride),
        "RLE 输入必须由完整像素组成，当前 {} 字节，像素宽度 {stride}",
        data.len()
    );
    let limit = 127;
    let mut stream = data.chunks_exact(stride).peekable();
    let mut literals = None;
    while let Some(px) = stream.next() {
        let mut n = 1u8;
        while n < limit && stream.next_if_eq(&px).is_some() {
            n += 1;
        }
        // I8 groups up to 127 literals per
        // packet. The EasyFace encoders use individual literals.
        if group_literals && n == 1 {
            let at = *literals.get_or_insert_with(|| {
                result.push(0x80);
                result.len() - 1
            });
            result[at] += 1;
            if result[at] == 0xff {
                literals = None;
            }
            result.extend_from_slice(px);
            continue;
        }
        literals = None;
        result.push(if n == 1 { 0x81 } else { n });
        result.extend_from_slice(px);
    }
    Ok(())
}

pub(crate) fn expand(
    mut rest: &[u8],
    stride: usize,
    mut remaining: usize,
    mut output: Option<&mut Vec<u8>>,
) -> Result<()> {
    while let Some((&tag, tail)) = rest.split_first() {
        let n = usize::from(tag & 127);
        ensure!(
            n > 0 && n <= remaining,
            "游程长度 {n} 超出剩余像素 {remaining}"
        );
        let literal = tag & 128 != 0;
        let take = if literal { n * stride } else { stride };
        let block = tail.get(..take).context("游程数据不完整")?;
        if let Some(out) = output.as_mut() {
            if literal {
                out.extend_from_slice(block);
            } else {
                for _ in 0..n {
                    out.extend_from_slice(block);
                }
            }
        }
        remaining -= n;
        rest = &tail[take..];
    }
    ensure!(remaining == 0, "解压后缺少 {remaining} 个像素");
    Ok(())
}

pub fn expand_frame(
    frame: &[u8],
    stride: usize,
    pixels: usize,
    output: Option<&mut Vec<u8>>,
) -> Result<()> {
    ensure!(
        frame.len() >= 8 && u32::from_le_bytes(frame[..4].try_into().unwrap()) == 0x5aa521e0,
        "压缩头魔数错误或被截断"
    );
    let spec = u32::from_le_bytes(frame[4..8].try_into().unwrap()) as usize;
    ensure!(
        stride > 0 && spec & 15 == stride && pixels.checked_mul(stride) == Some(spec >> 4),
        "解压尺寸或像素宽度不符"
    );
    expand(&frame[8..], stride, pixels, output)
}
