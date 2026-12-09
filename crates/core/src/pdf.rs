//! 画像（JPEG）を1ページに1枚ずつ貼った PDF を作る（仕様書 13.4.1）。
//! 文字は画像の中に描いてあるので、フォントを埋め込まなくてよい（ライブラリも使わない）。

pub struct PdfImagePage {
    /// JPEG のバイト列
    pub jpeg: Vec<u8>,
    /// 画像の画素数
    pub width: u32,
    pub height: u32,
}

/// A4 の幅（ポイント）
pub const A4_WIDTH_PT: f64 = 595.28;

pub fn make_image_pdf(pages: &[PdfImagePage], page_width_pt: f64) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let count = 3 + pages.len() * 3;
    let mut offsets = vec![0usize; count];
    fn obj(out: &mut Vec<u8>, offsets: &mut [usize], id: usize, body: impl FnOnce(&mut Vec<u8>)) {
        offsets[id] = out.len();
        out.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        body(out);
        out.extend_from_slice(b"\nendobj\n");
    }
    let fmt = |v: f64| format!("{v:.2}");
    // 1: カタログ、2: ページの一覧、以降はページごとに ページ・画像・中身 の3つ
    let page_ids: Vec<usize> = (0..pages.len()).map(|i| 3 + i * 3).collect();
    // 前の版は "%\xE2\xE3\xCF\xD3" を UTF-8 で書いていたので同じバイト列にする
    out.extend_from_slice("%PDF-1.4\n%\u{e2}\u{e3}\u{cf}\u{d3}\n".as_bytes());
    obj(&mut out, &mut offsets, 1, |o| {
        o.extend_from_slice(b"<< /Type /Catalog /Pages 2 0 R >>")
    });
    let kids = page_ids
        .iter()
        .map(|id| format!("{id} 0 R"))
        .collect::<Vec<_>>()
        .join(" ");
    obj(&mut out, &mut offsets, 2, |o| {
        o.extend_from_slice(
            format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len()).as_bytes(),
        )
    });
    for (i, p) in pages.iter().enumerate() {
        let id = page_ids[i];
        let w = page_width_pt;
        let h = page_width_pt * p.height as f64 / p.width as f64;
        obj(&mut out, &mut offsets, id, |o| {
            o.extend_from_slice(
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /XObject << /Im0 {} 0 R >> >> /Contents {} 0 R >>",
                    fmt(w),
                    fmt(h),
                    id + 1,
                    id + 2
                )
                .as_bytes(),
            )
        });
        obj(&mut out, &mut offsets, id + 1, |o| {
            o.extend_from_slice(
                format!(
                    "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
                    p.width,
                    p.height,
                    p.jpeg.len()
                )
                .as_bytes(),
            );
            o.extend_from_slice(&p.jpeg);
            o.extend_from_slice(b"\nendstream");
        });
        let content = format!("q {} 0 0 {} 0 0 cm /Im0 Do Q", fmt(w), fmt(h));
        obj(&mut out, &mut offsets, id + 2, |o| {
            o.extend_from_slice(
                format!(
                    "<< /Length {} >>\nstream\n{content}\nendstream",
                    content.len()
                )
                .as_bytes(),
            )
        });
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {count}\n0000000000 65535 f \n").as_bytes());
    for off in offsets.iter().skip(1) {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    out
}
