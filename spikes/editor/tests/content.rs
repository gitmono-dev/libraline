use gpui_rich::{
    layout::{line::layout_paragraph, shaper::MockShaper},
    model::{
        block::Document,
        inline::{ImageAssetId, InlineContent, InlineObject},
        payload::CustomPayload,
        selection::Affinity,
        source::{SourceBuffer, SourceEdit, SourceEditError},
        style::{BlockStyle, DocumentLayoutConfig, InlineStyle, RgbaColor, StyleSheet},
    },
};
use libraline_editor_spike::byte_gap;
use serde_json::{Value, json};

const RICH: &str = include_str!("../../../tests/fixtures/work-note/rich.json");
const SOURCE: &str = include_str!("../../../tests/fixtures/work-note/source.md");
const EDITED: &[u8] = include_bytes!("../../../tests/fixtures/work-note/edited.md");

#[test]
fn byte_range_preserves_markdown_and_rejects_stale_source() {
    let mut buffer = SourceBuffer::new(SOURCE.into());
    let rev = buffer.revision();
    let start = SOURCE.find("草稿").unwrap();
    let edit = SourceEdit {
        range: start..start + "草稿".len(),
        text: "已确认".into(),
    };
    assert!(buffer.apply(rev, vec![edit.clone()]).unwrap().is_some());
    assert_eq!(buffer.text().as_bytes(), EDITED);
    let current = buffer.revision();
    assert_ne!(current, rev);
    assert!(matches!(
        buffer.apply(rev, vec![edit]),
        Err(SourceEditError::StaleRevision { .. })
    ));
    assert_eq!(buffer.text().as_bytes(), EDITED);
    assert_eq!(buffer.revision(), current);
}

fn project(f: &Value) -> InlineContent {
    let mut body = InlineContent::empty();
    for span in f["spans"].as_array().unwrap() {
        let mut style = InlineStyle::default();
        if let Some(marks) = span["marks"].as_array() {
            for mark in marks {
                style = match mark.as_str().unwrap() {
                    "bold" => style.with_weight(InlineStyle::bold().weight.unwrap()),
                    "italic" => style.with_italic(true),
                    "highlight" => style.with_background(RgbaColor::rgb(255, 240, 120)),
                    "strike" => style.with_strikethrough(true),
                    _ => panic!("unknown mark"),
                };
            }
        }
        if let Some(s) = span["text"].as_str() {
            body.push_text(s, style);
        } else if span["softBreak"] == true {
            body.push_text("\n", style);
        } else if let Some(code) = span["code"].as_str() {
            body.push_text(code, style.with_font_family("monospace"));
        } else if let Some(href) = span["href"].as_str() {
            body.push_text(span["label"].as_str().unwrap(), style.with_link(href));
        } else {
            let object = if let Some(image) = span["image"].as_str() {
                InlineObject::Image {
                    asset_id: ImageAssetId::new(image).unwrap(),
                    alt: span["alt"].as_str().unwrap().into(),
                    width_pt: 12.,
                    height_pt: 12.,
                    valign: Default::default(),
                }
            } else {
                let mut data = span.clone();
                let kind = if let Some(target) = span["reference"].as_array() {
                    let ids: Value = serde_json::from_str(include_str!(
                        "../../../tests/fixtures/work-note/block-id.json"
                    ))
                    .unwrap();
                    data["reference"][1] = ids["aliases"][target[1].as_str().unwrap()].clone();
                    "reference"
                } else {
                    assert!(span["formula"].is_string());
                    "formula"
                };
                InlineObject::Custom {
                    kind: kind.into(),
                    data: CustomPayload::from_json(data),
                }
            };
            body.push_object(object, style);
        }
    }
    body
}

#[test]
fn style_split_graphemes_atoms_and_headless_layout() {
    let f: Value = serde_json::from_str(RICH).unwrap();
    let body = project(&f);
    let style = InlineStyle::bold()
        .with_italic(true)
        .with_background(RgbaColor::rgb(255, 240, 120))
        .with_strikethrough(true);
    let split = byte_gap(&body.text, 2).unwrap();
    assert_eq!(split, "中文".len());
    let mut left = body.slice(0..split);
    let right = body.slice(split..body.len());
    assert_eq!(left.style_at(0), style);
    assert_eq!(right.style_at(0), style);
    assert!(right.text.starts_with("🧭格式\ne\u{301}👨‍👩‍👧‍👦"));
    left.insert_content_preserving_object_ids(left.len(), &right);
    assert_eq!(left.text, body.text);
    assert_eq!(left.spans, body.spans);
    assert_eq!(left.objects, body.objects);
    assert_eq!(body.objects.len(), 3);
    assert_eq!(body.text.matches('\u{fffc}').count(), 3);
    for entry in &body.objects {
        let offset = entry.byte_offset;
        assert!(body.text[offset..].starts_with('\u{fffc}'));
        let one = body.slice(offset..offset + 3);
        assert_eq!(one.objects.len(), 1);
        assert_eq!(one.objects[0].object, entry.object);
    }
    let InlineObject::Custom { data, .. } = &body.objects[2].object else {
        panic!("reference lost")
    };
    assert_eq!(
        data.to_json().unwrap()["reference"],
        json!(["A", "Q00000000001"])
    );

    let mut doc = Document::new();
    let id = doc.add_heading(2, body.clone());
    let code = doc.add_code_block(None, InlineContent::plain(f["codeBlock"].as_str().unwrap()));
    // Codec probe only. Work Note identity is persisted separately in replay.rs.
    let restored: Document = serde_json::from_slice(&serde_json::to_vec(&doc).unwrap()).unwrap();
    let inline = restored
        .find_block(id)
        .unwrap()
        .kind()
        .inline_content()
        .unwrap();
    assert_eq!(inline, &body);
    assert_eq!(
        restored
            .find_block(code)
            .unwrap()
            .kind()
            .inline_content()
            .unwrap()
            .text,
        f["codeBlock"]
    );

    let layout = layout_paragraph(
        inline,
        &BlockStyle::default(),
        &StyleSheet::default(),
        &DocumentLayoutConfig::default(),
        600.,
        1.,
        &mut MockShaper,
    );
    assert!(layout.lines.len() >= 2);
    let mut i = 0;
    while let Some(offset) = byte_gap(&body.text, i) {
        let units = body.text[..offset].encode_utf16().count();
        assert_eq!(body.utf8_to_utf16(offset), units);
        assert_eq!(body.utf16_to_utf8(units), offset);
        let rect = layout.caret_rect(offset, Affinity::Downstream);
        assert!(rect.x.is_finite() && rect.y.is_finite() && rect.height > 0.);
        i += 1;
    }
    let combined = "e\u{301}👨‍👩‍👧‍👦";
    assert_eq!(byte_gap(combined, 1), Some(3));
    assert_eq!(byte_gap(combined, 2), Some(combined.len()));
    assert_eq!(byte_gap(combined, 3), None);
}
