use super::{
    Fns, FramePixels, RP_API_TYPE, RP_BLOCK_FOR_TARGET_TIME, err_str, mpv_handle, mpv_render_context, mpv_render_param,
};
use anyhow::{Context, Result, anyhow, ensure};
use glow::HasContext;
use gpui_wgpu::wgpu::{self, hal};
use khronos_egl as egl;
use std::cell::OnceCell;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr;
use std::sync::Arc;

const RP_OPENGL_INIT_PARAMS: c_int = 2;
const RP_OPENGL_FBO: c_int = 3;
const RP_WL_DISPLAY: c_int = 9;
const RP_ADVANCED_CONTROL: c_int = 10;

type Egl = egl::DynamicInstance<egl::EGL1_4>;

#[repr(C)]
struct GlInit {
    get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    context: *mut c_void,
    extra_exts: *const c_char, // Read by libmpv.so.1.
}

#[repr(C)]
struct GlFbo {
    fbo: c_int,
    width: c_int,
    height: c_int,
    internal_format: c_int,
}

unsafe extern "C" fn get_proc_address(context: *mut c_void, name: *const c_char) -> *mut c_void {
    let egl = unsafe { &*context.cast::<Egl>() };
    let name = unsafe { CStr::from_ptr(name) };
    name.to_str().ok().and_then(|name| egl.get_proc_address(name)).map_or(ptr::null_mut(), |f| f as *mut c_void)
}

struct SharedContext<'a> {
    egl: &'a Egl,
    display: egl::Display,
    context: egl::Context,
}

impl<'a> SharedContext<'a> {
    fn new(hal: &'a hal::gles::Device) -> Result<Self> {
        let adapter = hal.context();
        let egl = adapter.egl_instance().context("missing EGL instance")?;
        let display = *adapter.raw_display().context("missing EGL display")?;
        let parent = unsafe { egl::Context::from_ptr(adapter.raw_context()) };
        let id = egl.query_context(display, parent, egl::CONFIG_ID)?;
        let config =
            egl.choose_first_config(display, &[egl::CONFIG_ID, id, egl::NONE])?.context("missing wgpu EGL config")?;
        let api = egl.query_context(display, parent, egl::CONTEXT_CLIENT_TYPE)? as egl::Enum;
        egl.bind_api(api)?;
        let minor = if api == egl::OPENGL_API { 3 } else { 0 };
        let attrs = [egl::CONTEXT_MAJOR_VERSION, 3, egl::CONTEXT_MINOR_VERSION, minor, egl::NONE];
        let context = egl.create_context(display, config, Some(parent), &attrs)?;
        Ok(Self { egl, display, context })
    }

    fn bind(&self) -> Result<()> {
        if self.egl.get_current_context() != Some(self.context) {
            self.egl.make_current(self.display, None, None, Some(self.context))?;
        }
        Ok(())
    }
}

impl Drop for SharedContext<'_> {
    fn drop(&mut self) {
        let _ = self.egl.make_current(self.display, None, None, None);
        let _ = self.egl.destroy_context(self.display, self.context);
    }
}

const CROP_SIZE: i32 = 256;

impl super::RenderTarget {
    pub(super) fn sample_size(&self, picture: u64, new_picture: bool) -> Option<(i32, i32)> {
        let index = picture - self.video_start;
        let retry_first = index == 1 && self.last_glow.is_none();
        if !(retry_first || new_picture && index % 10 == 1) {
            return None;
        }
        let settings = crate::store::settings_snapshot();
        if new_picture && settings.aspect_mode == "auto" {
            Some((CROP_SIZE, CROP_SIZE))
        } else if settings.ambient_mode && self.glow_due() {
            let (cols, rows) = super::AMBIENT_GRID;
            Some((cols as i32, rows as i32))
        } else {
            None
        }
    }
}

#[derive(Default)]
struct Sampler {
    fbo: OnceCell<Option<glow::Framebuffer>>,
}

impl Sampler {
    unsafe fn target(gl: &glow::Context) -> Result<glow::Framebuffer> {
        unsafe {
            let fbo = gl.create_framebuffer().map_err(|e| anyhow!(e))?;
            let buffer = gl.create_renderbuffer().map_err(|e| anyhow!(e))?;
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(buffer));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::RGBA8, CROP_SIZE, CROP_SIZE);
            gl.bind_renderbuffer(glow::RENDERBUFFER, None);
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(fbo));
            gl.framebuffer_renderbuffer(
                glow::DRAW_FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::RENDERBUFFER,
                Some(buffer),
            );
            let status = gl.check_framebuffer_status(glow::DRAW_FRAMEBUFFER);
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, None);
            // The unbound FBO retains the buffer until this private context is destroyed.
            gl.delete_renderbuffer(buffer);
            ensure!(status == glow::FRAMEBUFFER_COMPLETE, "incomplete sample framebuffer: {status:#x}");
            Ok(fbo)
        }
    }

    unsafe fn sample(
        &mut self,
        gl: &glow::Context,
        source: glow::Framebuffer,
        width: i32,
        height: i32,
        size: (i32, i32),
    ) -> Option<image::RgbaImage> {
        let (w, h) = size;
        unsafe {
            let target = self.fbo.get_or_init(|| Self::target(gl).inspect_err(|e| eprintln!("[mpv] {e}")).ok());
            let target = (*target)?;
            let mut sample = image::RgbaImage::new(w as u32, h as u32);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(source));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(target));
            gl.disable(glow::SCISSOR_TEST);
            gl.blit_framebuffer(0, 0, width, height, 0, 0, w, h, glow::COLOR_BUFFER_BIT, glow::LINEAR);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(target));
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
            gl.pixel_store_i32(glow::PACK_ROW_LENGTH, 0);
            gl.pixel_store_i32(glow::PACK_SKIP_ROWS, 0);
            gl.pixel_store_i32(glow::PACK_SKIP_PIXELS, 0);
            gl.read_pixels(0, 0, w, h, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut sample)));
            let error = gl.get_error();
            if error != glow::NO_ERROR {
                eprintln!("[mpv] OpenGL frame sample: {error:#x}");
                return None;
            }
            Some(sample)
        }
    }
}

pub(super) struct Renderer<'a> {
    device: &'a Arc<wgpu::Device>,
    hal: &'a hal::gles::Device,
    gl: glow::Context,
    context: SharedContext<'a>,
    _wayland: Option<wayland_client::Connection>,
    fbo: glow::Framebuffer,
    sampler: Sampler,
}

impl<'a> Renderer<'a> {
    pub(super) unsafe fn new(
        device: &'a Arc<wgpu::Device>,
        hal: &'a hal::gles::Device,
        f: &Fns,
        handle: *mut mpv_handle,
    ) -> Result<(Self, *mut mpv_render_context)> {
        let context = SharedContext::new(hal)?;
        context.bind()?;
        let egl = context.egl;
        let gl = unsafe {
            glow::Context::from_loader_function(|name| {
                egl.get_proc_address(name).map_or(ptr::null(), |f| f as *const c_void)
            })
        };
        let version = gl.version();
        let minimum = if version.is_embedded { (3, 0) } else { (4, 2) };
        ensure!(
            (version.major, version.minor) >= minimum || gl.supported_extensions().contains("GL_ARB_texture_storage"),
            "OpenGL texture storage unavailable on {version:?}"
        );
        let fbo = unsafe { gl.create_framebuffer() }.map_err(|e| anyhow!(e))?;
        let wayland = wayland_client::Connection::connect_to_env().ok();
        let mut init =
            GlInit { get_proc_address, context: ptr::from_ref(egl).cast_mut().cast(), extra_exts: ptr::null() };
        // GPU screenshots need mpv to dispatch work to our render thread, even while paused.
        let mut advanced: c_int = 1;
        let mut params = [
            mpv_render_param { kind: RP_ADVANCED_CONTROL, data: ptr::from_mut(&mut advanced).cast() },
            mpv_render_param { kind: RP_API_TYPE, data: c"opengl".as_ptr().cast_mut().cast() },
            mpv_render_param { kind: RP_OPENGL_INIT_PARAMS, data: ptr::from_mut(&mut init).cast() },
            mpv_render_param { kind: 0, data: ptr::null_mut() },
            mpv_render_param { kind: 0, data: ptr::null_mut() },
        ];
        if let Some(connection) = &wayland {
            params[3] = mpv_render_param { kind: RP_WL_DISPLAY, data: connection.backend().display_ptr().cast() };
        }
        let mut raw = ptr::null_mut();
        let rc = unsafe { (f.rc_create)(&mut raw, handle, params.as_mut_ptr()) };
        ensure!(rc >= 0, "libmpv OpenGL: {}", err_str(rc));
        Ok((Self { device, hal, gl, context, _wayland: wayland, fbo, sampler: Sampler::default() }, raw))
    }

    pub(super) fn bind(&self) -> Result<()> {
        self.context.bind()
    }

    pub(super) unsafe fn render(
        &mut self,
        f: &Fns,
        raw: *mut mpv_render_context,
        width: u32,
        height: u32,
        sample_size: Option<(i32, i32)>,
    ) -> Result<FramePixels> {
        let gl = &self.gl;
        let w = width as i32;
        let h = height as i32;
        let (texture, sample) = unsafe {
            let texture = gl.create_texture().map_err(|e| anyhow!(e))?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_storage_2d(glow::TEXTURE_2D, 1, glow::RGBA8, w, h);
            gl.bind_texture(glow::TEXTURE_2D, None);
            let sample = self.draw(f, raw, texture, w, h, sample_size).inspect_err(|_| self.gl.delete_texture(texture))?;
            // The UI can sample this texture immediately in a different context.
            self.gl.finish();
            (texture, sample)
        };

        let desc = wgpu::TextureDescriptor {
            label: Some("mpv frame"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        };
        let hal_desc = hal::TextureDescriptor {
            label: desc.label,
            size: desc.size,
            mip_level_count: desc.mip_level_count,
            sample_count: desc.sample_count,
            dimension: desc.dimension,
            format: desc.format,
            usage: wgpu::TextureUses::RESOURCE,
            memory_flags: hal::MemoryFlags::empty(),
            view_formats: vec![],
        };
        // The FBO has been detached. wgpu takes sole ownership of the initialized texture.
        let texture = unsafe {
            let texture = self.hal.texture_from_raw(texture.0, &hal_desc, None);
            self.device.create_texture_from_hal::<hal::api::Gles>(texture, &desc, hal_desc.usage)
        };
        Ok(FramePixels::Texture(Arc::new(gpui_wgpu::video_image(self.device, texture)), sample))
    }

    unsafe fn draw(
        &mut self,
        f: &Fns,
        raw: *mut mpv_render_context,
        texture: glow::Texture,
        width: i32,
        height: i32,
        sample_size: Option<(i32, i32)>,
    ) -> Result<Option<image::RgbaImage>> {
        let gl = &self.gl;
        unsafe {
            let fbo = self.fbo;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(texture), 0);
            let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            if status != glow::FRAMEBUFFER_COMPLETE {
                return Err(anyhow!("incomplete mpv framebuffer: {status:#x}"));
            }
            let mut target = GlFbo { fbo: fbo.0.get() as c_int, width, height, internal_format: glow::RGBA8 as c_int };
            let mut no_block: c_int = 0;
            let mut params = [
                mpv_render_param { kind: RP_OPENGL_FBO, data: ptr::from_mut(&mut target).cast() },
                mpv_render_param { kind: RP_BLOCK_FOR_TARGET_TIME, data: ptr::from_mut(&mut no_block).cast() },
                mpv_render_param { kind: 0, data: ptr::null_mut() },
            ];
            let rc = (f.rc_render)(raw, params.as_mut_ptr());
            let sample = if rc >= 0 {
                sample_size.and_then(|size| self.sampler.sample(gl, fbo, width, height, size))
            } else {
                None
            };
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, None, 0);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            ensure!(rc >= 0, "libmpv render: {}", err_str(rc));
            Ok(sample)
        }
    }
}
