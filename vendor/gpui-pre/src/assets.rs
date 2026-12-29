use crate::{DevicePixels, Pixels, Result, SharedString, Size, size};
use smallvec::SmallVec;

use image::{Delay, Frame};
use std::{
    borrow::Cow,
    fmt,
    hash::Hash,
    sync::atomic::{AtomicUsize, Ordering::SeqCst},
};

/// A source of assets for this app to use.
pub trait AssetSource: 'static + Send + Sync {
    /// Load the given asset from the source path.
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>>;

    /// List the assets at the given path.
    fn list(&self, path: &str) -> Result<Vec<SharedString>>;
}

impl AssetSource for () {
    fn load(&self, _path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(None)
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(vec![])
    }
}

/// A unique identifier for the image cache
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct ImageId(pub usize);

#[derive(PartialEq, Eq, Hash, Clone)]
#[expect(missing_docs)]
pub struct RenderImageParams {
    pub image_id: ImageId,
    pub frame_index: usize,
}

/// A cached image backed by BGRA frames or a platform texture.
pub struct RenderImage {
    /// The ID associated with this image
    pub id: ImageId,
    /// The scale factor of this image on render.
    pub(crate) scale_factor: f32,
    data: RenderImageData,
}

enum RenderImageData {
    Frames(SmallVec<[Frame; 1]>),
    #[cfg(target_os = "linux")]
    Texture {
        size: Size<DevicePixels>,
        source: Box<dyn std::any::Any + Send + Sync>,
    },
}

impl PartialEq for RenderImage {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for RenderImage {}

impl RenderImage {
    /// Create a new image from the given data.
    pub fn new(data: impl Into<SmallVec<[Frame; 1]>>) -> Self {
        Self::from_data(RenderImageData::Frames(data.into()))
    }

    #[cfg(target_os = "linux")]
    #[doc(hidden)]
    pub fn from_texture(
        size: Size<DevicePixels>,
        source: impl std::any::Any + Send + Sync,
    ) -> Self {
        Self::from_data(RenderImageData::Texture {
            size,
            source: Box::new(source),
        })
    }

    fn from_data(data: RenderImageData) -> Self {
        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

        Self {
            id: ImageId(NEXT_ID.fetch_add(1, SeqCst)),
            scale_factor: 1.0,
            data,
        }
    }

    fn frames(&self) -> &[Frame] {
        match &self.data {
            RenderImageData::Frames(frames) => frames,
            #[cfg(target_os = "linux")]
            RenderImageData::Texture { .. } => &[],
        }
    }

    #[doc(hidden)]
    pub fn atlas_tile(
        &self,
        atlas: &dyn crate::PlatformAtlas,
        frame_index: usize,
    ) -> Result<crate::AtlasTile> {
        let params = RenderImageParams {
            image_id: self.id,
            frame_index,
        };
        #[cfg(target_os = "linux")]
        if let RenderImageData::Texture { source, .. } = &self.data {
            assert_eq!(frame_index, 0);
            return atlas.get_or_insert_texture(params, source.as_ref());
        }

        atlas
            .get_or_insert_with(params.into(), &mut || {
                let bytes = self
                    .as_bytes(frame_index)
                    .expect("invalid image frame index");
                Ok(Some((self.size(frame_index), Cow::Borrowed(bytes))))
            })?
            .ok_or_else(|| anyhow::anyhow!("image was not added to the atlas"))
    }

    /// Convert this image into a byte slice.
    pub fn as_bytes(&self, frame_index: usize) -> Option<&[u8]> {
        self.frames()
            .get(frame_index)
            .map(|frame| frame.buffer().as_raw().as_slice())
    }

    /// Get the size of this image, in pixels.
    pub fn size(&self, frame_index: usize) -> Size<DevicePixels> {
        #[cfg(target_os = "linux")]
        if let RenderImageData::Texture { size, .. } = &self.data
            && frame_index == 0
        {
            return *size;
        }
        self.frames()
            .get(frame_index)
            .map(|frame| {
                let (width, height) = frame.buffer().dimensions();
                size(width.into(), height.into())
            })
            .unwrap_or_default()
    }

    /// Get the size of this image, in pixels for display, adjusted for the scale factor.
    pub(crate) fn render_size(&self, frame_index: usize) -> Size<Pixels> {
        self.size(frame_index)
            .map(|v| (v.0 as f32 / self.scale_factor).into())
    }

    /// Get the delay of this frame from the previous
    pub fn delay(&self, frame_index: usize) -> Delay {
        self.frames()
            .get(frame_index)
            .map(|frame| frame.delay())
            .unwrap_or(Delay::from_numer_denom_ms(100, 1))
    }

    /// Get the number of frames for this image.
    pub fn frame_count(&self) -> usize {
        match &self.data {
            RenderImageData::Frames(frames) => frames.len(),
            #[cfg(target_os = "linux")]
            RenderImageData::Texture { .. } => 1,
        }
    }
}

impl fmt::Debug for RenderImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImageData")
            .field("id", &self.id)
            .field("size", &self.size(0))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smallvec::SmallVec;

    #[test]
    fn empty_render_image_does_not_panic() {
        let image = RenderImage::new(SmallVec::new());
        assert_eq!(image.frame_count(), 0);
        assert_eq!(image.size(0), Size::default());
        assert_eq!(image.as_bytes(0), None);
        assert_eq!(image.render_size(0), Size::default());
        assert_eq!(image.delay(0), Delay::from_numer_denom_ms(100, 1));
        let _ = format!("{image:?}");
    }
}
