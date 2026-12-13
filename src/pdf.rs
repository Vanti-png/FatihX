// SPDX-License-Identifier: GPL-3.0-or-later
//! JPEG sayfalardan bağımlılıksız PDF üretir.

pub struct Sheet { pub jpeg: Vec<u8>, pub width: u32, pub height: u32 }

pub fn build(pages: &[Sheet]) -> Vec<u8> {
    let (mut out, mut offsets) = (b"%PDF-1.4\n".to_vec(), vec![]);
    let mut object = |out: &mut Vec<u8>, head: String, stream: Option<&[u8]>| {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{head}\n", offsets.len()).bytes());
        if let Some(s) = stream { out.extend(b"stream\n"); out.extend(s); out.extend(b"\nendstream\n"); }
        out.extend(b"endobj\n");
    };
    let kids: String = (0..pages.len()).map(|i| format!("{} 0 R ", 3 + i * 3)).collect();
    object(&mut out, "<< /Type /Catalog /Pages 2 0 R >>".into(), None);
    object(&mut out, format!("<< /Type /Pages /Count {} /Kids [{kids}] >>", pages.len()), None);
    for (i, p) in pages.iter().enumerate() {
        let (id, w, h) = (3 + i * 3, 842, (842. * p.height as f32 / p.width.max(1) as f32).round());
        let content = format!("q {w} 0 0 {h} 0 0 cm /Im Do Q");
        object(&mut out, format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Resources << /XObject << /Im {} 0 R >> >> /Contents {} 0 R >>", id + 1, id + 2), None);
        object(&mut out, format!("<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>", p.width, p.height, p.jpeg.len()), Some(&p.jpeg));
        object(&mut out, format!("<< /Length {} >>", content.len()), Some(content.as_bytes()));
    }
    let (start, count) = (out.len(), offsets.len() + 1);
    out.extend(format!("xref\n0 {count}\n0000000000 65535 f \n").bytes());
    for o in &offsets { out.extend(format!("{o:010} 00000 n \n").bytes()); }
    out.extend(format!("trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n").bytes());
    out
}

#[cfg(test)]
#[test] fn xref_konumlari_nesneleri_gosterir() {
    let pdf = build(&[Sheet { jpeg: vec![0xff, 0xd8, 0xff], width: 1920, height: 1080 }, Sheet { jpeg: vec![1], width: 10, height: 10 }]);
    let find = |s: &[u8]| pdf.windows(s.len()).position(|w| w == s).unwrap();
    let table = String::from_utf8(pdf[find(b"xref\n")..].to_vec()).unwrap();
    let rows: Vec<usize> = table.lines().filter_map(|l| l.strip_suffix(" 00000 n ")?.parse().ok()).collect();
    assert_eq!(rows.len(), 8);
    for (i, at) in rows.iter().enumerate() { assert!(pdf[*at..].starts_with(format!("{} 0 obj", i + 1).as_bytes())); }
    assert!(table.contains(&format!("startxref\n{}\n", find(b"xref\n"))));
}
