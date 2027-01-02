//! Decoded locally. Neither user input nor clipboard URLs become provider IDs.
use gpui_kit::ImageFormat;
use gpui_rich::{
    gpui::asset::MemoryAssetProvider,
    model::inline::{ChipKind, ImageAssetId, InlineObject, InlineVAlign},
};
use libraline_core::{Error, Result, Span};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Read, path::Path, sync::Arc};

#[derive(Clone)]
pub struct Raster {
    pub key: String,
    pub bytes: Vec<u8>,
    format: ImageFormat,
    size: (u32, u32),
}
impl Raster {
    pub fn read(path: &Path) -> Result<Self> {
        let file = std::fs::File::open(path).map_err(|_| Error::Missing)?;
        if !file.metadata().map_err(|_| Error::Missing)?.is_file() {
            return Err(Error::Range);
        }
        let mut bytes = vec![];
        file.take((16 << 20) + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| Error::Range)?;
        Self::decode(bytes)
    }
    pub fn decode(bytes: Vec<u8>) -> Result<Self> {
        let (format, size) = libraline_store::validate_image(&bytes)?;
        let format = match format {
            image::ImageFormat::Png => ImageFormat::Png,
            image::ImageFormat::Jpeg => ImageFormat::Jpeg,
            _ => return Err(Error::Range),
        };
        Ok(Self {
            key: format!("{:x}", Sha256::digest(&bytes)),
            bytes,
            format,
            size,
        })
    }
    fn id(&self) -> ImageAssetId {
        ImageAssetId::new(&format!("memory:{}", self.key)).unwrap()
    }
    fn object(&self, alt: &str, math: bool) -> InlineObject {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let scale = (220. / w)
            .min(144. / h)
            .min(if math { 0.375 } else { 0.75 });
        InlineObject::Image {
            asset_id: self.id(),
            alt: alt.into(),
            width_pt: (w * scale).max(1.),
            height_pt: (h * scale).max(1.),
            valign: InlineVAlign::Middle,
        }
    }
}
fn render(source: &str) -> Option<Raster> {
    if source.trim().is_empty() || source.len() > 4096 {
        return None;
    }
    std::panic::catch_unwind(|| {
        let ast = ratex_parser::parse(source).ok()?;
        let layout = ratex_layout::layout(&ast, &Default::default());
        ratex_layout::validate_layout(&layout).ok()?;
        let list = ratex_layout::to_display_list(&layout);
        let png = ratex_render::render_to_png(
            &list,
            &ratex_render::RenderOptions {
                font_size: 36.,
                padding: 4.,
                ..Default::default()
            },
        )
        .ok()?;
        Raster::decode(png).ok()
    })
    .ok()
    .flatten()
}
#[derive(Default)]
pub struct Assets {
    pub labels: BTreeMap<(libraline_core::graph::Target, String), String>,
    pub provider: Arc<MemoryAssetProvider>,
    pub images: BTreeMap<String, Raster>,
    math: BTreeMap<String, Option<Raster>>,
}
impl Assets {
    pub fn insert(&mut self, r: Raster) {
        self.provider
            .insert_encoded(r.id(), r.format, r.bytes.clone());
        self.images.insert(r.key.clone(), r);
    }
    pub fn object(&mut self, s: &Span) -> InlineObject {
        let missing = |label: String| InlineObject::SmartChip {
            kind: ChipKind::Tag,
            label,
            accent: None,
        };
        match s {
            Span::Image { asset, alt } => self.images.get(asset).map_or_else(
                || missing(format!("Image unavailable · {alt}")),
                |r| r.object(alt, false),
            ),
            Span::Formula(source) => self
                .math
                .entry(source.clone())
                .or_insert_with(|| {
                    let result = render(source);
                    if let Some(r) = &result {
                        self.provider
                            .insert_encoded(r.id(), r.format, r.bytes.clone())
                    }
                    result
                })
                .as_ref()
                .map_or_else(
                    || missing(format!("Formula error · {source}")),
                    |r| r.object(source, true),
                ),
            Span::Text(..) | Span::Break => unreachable!("text has no inline object"),
            Span::Page { .. } | Span::Reference { .. } => {
                let target = libraline_core::graph::Target::of(s).unwrap();
                let alias = s.label();
                let resolved = self
                    .labels
                    .get(&(target, alias.to_owned()))
                    .cloned()
                    .unwrap_or_else(|| alias.to_owned());
                InlineObject::custom::<super::inline_link::Reference>((
                    super::inline_link::display_label(target, alias, resolved),
                    target.block.is_none(),
                ))
            }
        }
    }
}

impl Assets {
    pub fn collect<'a>(
        &mut self,
        bodies: impl Iterator<Item = &'a libraline_core::Body>,
    ) -> Vec<ImageAssetId> {
        use std::collections::BTreeSet;
        if self.images.is_empty() && self.math.is_empty() {
            return vec![];
        }
        let mut images = BTreeSet::new();
        let mut math = BTreeSet::new();
        for s in bodies.flat_map(|b| &b.0) {
            match s {
                Span::Image { asset, .. } => {
                    images.insert(asset.as_str());
                }
                Span::Formula(src) => {
                    math.insert(src.as_str());
                }
                _ => {}
            }
        }
        let mut removed = BTreeSet::new();
        self.images.retain(|id, _| {
            if images.contains(id.as_str()) {
                true
            } else {
                removed.insert(id.clone());
                false
            }
        });
        self.math.retain(|src, r| {
            if math.contains(src.as_str()) {
                true
            } else {
                if let Some(r) = r {
                    removed.insert(r.key.clone());
                }
                false
            }
        });
        for r in self.images.values().chain(self.math.values().flatten()) {
            removed.remove(&r.key);
        }
        removed
            .into_iter()
            .map(|key| {
                let id = ImageAssetId::new(&format!("memory:{key}")).unwrap();
                self.provider.remove(&id);
                id
            })
            .collect()
    }
}
