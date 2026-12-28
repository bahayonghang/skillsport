//! Atlas tiles do not expose D3D resources. Remember only a glyph's raster
//! key, never its placement or pixels. For other sprites GPUI supplies the
//! asset builder on every paint, including cache hits. Resolve it only in an
//! authorized source scope, not in an ordinary frame or in the foreground.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{
    AtlasKey, AtlasTextureId, AtlasTile, DevicePixels, ImageId, PlatformAtlas, RenderGlyphParams,
    Result, Size,
};

type Tile = (AtlasTextureId, u32);

pub(super) enum Ink {
    Glyph(RenderGlyphParams),
    Asset(Arc<[u8]>),
}

pub(super) struct Atlas {
    native: Arc<dyn PlatformAtlas>,
    glyphs: RefCell<HashMap<Tile, RenderGlyphParams>>,
    assets: RefCell<HashMap<Tile, Arc<[u8]>>>,
    pub collecting: Cell<bool>,
    pub device_epoch: Cell<u64>,
    pub textures: RefCell<HashSet<ImageId>>,
}

fn tile_key(tile: &AtlasTile) -> Tile {
    (tile.texture_id, tile.tile_id.0)
}

impl Atlas {
    #[expect(
        clippy::arc_with_non_send_sync,
        reason = "GPUI's sprite_atlas ABI requires Arc even for its UI-thread-only Windows atlas"
    )]
    pub(super) fn new(native: Arc<dyn PlatformAtlas>) -> Arc<Self> {
        Arc::new(Self {
            native,
            glyphs: Default::default(),
            assets: Default::default(),
            collecting: Cell::new(false),
            device_epoch: Cell::new(0),
            textures: Default::default(),
        })
    }

    pub(super) fn clear_frame(&self) {
        self.collecting.set(false);
        self.assets.borrow_mut().clear();
    }

    /// 窗口销毁或提交被撤销时，可能已经没有下一帧调用 Window::drop_image。
    pub(super) fn release_backgrounds(&self) {
        for image_id in self.textures.borrow_mut().drain() {
            self.native.remove(&AtlasKey::from(gpui::RenderImageParams {
                image_id,
                frame_index: 0,
            }));
        }
    }

    pub(super) fn ink(&self, tile: &AtlasTile) -> Option<Ink> {
        let key = tile_key(tile);
        if let Some(bytes) = self.assets.borrow().get(&key) {
            return Some(Ink::Asset(bytes.clone()));
        }
        self.glyphs.borrow().get(&key).cloned().map(Ink::Glyph)
    }
}

impl PlatformAtlas for Atlas {
    fn get_or_insert_with<'a>(
        &self,
        key: AtlasKey,
        build: &mut dyn FnMut() -> Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>,
    ) -> Result<Option<AtlasTile>> {
        if let AtlasKey::Glyph(params) = &key {
            let tile = self.native.get_or_insert_with(key.clone(), build)?;
            if let Some(tile) = &tile {
                self.glyphs
                    .borrow_mut()
                    .insert(tile_key(tile), params.clone());
            }
            return Ok(tile);
        }
        if !self.collecting.get() {
            return self.native.get_or_insert_with(key, build);
        }
        let mut asset = None;
        let tile = self.native.get_or_insert_with(key, &mut || {
            let built = build()?;
            if let Some((_, bytes)) = &built {
                asset = Some(Arc::from(bytes.as_ref()));
            }
            Ok(built)
        })?;
        if let Some(tile) = &tile {
            let id = tile_key(tile);
            if !self.assets.borrow().contains_key(&id) {
                if asset.is_none() {
                    if let Ok(Some((_, bytes))) = build() {
                        asset = Some(Arc::from(bytes.as_ref()));
                    }
                }
                if let Some(data) = asset {
                    self.assets.borrow_mut().insert(id, data);
                }
            }
        }
        Ok(tile)
    }

    fn remove(&self, key: &AtlasKey) {
        self.native.remove(key);
        if let AtlasKey::Image(params) = key {
            self.textures.borrow_mut().remove(&params.image_id);
        }
    }

    fn remove_where(&self, predicate: &mut dyn FnMut(&AtlasKey) -> bool) {
        self.native.remove_where(&mut |key| {
            let remove = predicate(key);
            if remove {
                if let AtlasKey::Image(params) = key {
                    self.textures.borrow_mut().remove(&params.image_id);
                }
            }
            remove
        });
    }

    fn texture_bytes(&self, texture_id: AtlasTextureId) -> usize {
        self.native.texture_bytes(texture_id)
    }

    fn take_glyphs_invalidated(&self) -> bool {
        let changed = self.native.take_glyphs_invalidated();
        if changed {
            self.glyphs.borrow_mut().clear();
            // GPUI also invalidates glyphs when DPI changes, retaining images.
            // Only atlas removal can retire a counted image.
            self.device_epoch.set(self.device_epoch.get() + 1);
        }
        changed
    }
}
