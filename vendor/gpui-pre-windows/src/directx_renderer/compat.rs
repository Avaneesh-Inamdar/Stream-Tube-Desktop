//! Rendering helpers shared by the modern and the Windows 7 presentation paths.
use super::*;

pub(super) fn font_info() -> FontInfo {
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
            .expect("DirectWrite factory unavailable");
        let params = factory
            .CreateRenderingParams()
            .expect("DirectWrite rendering parameters unavailable");
        let grayscale_contrast = params
            .cast::<IDWriteRenderingParams1>()
            .ok()
            .map(|params| params.GetGrayscaleEnhancedContrast())
            .unwrap_or_else(|| params.GetEnhancedContrast());
        FontInfo {
            gamma_ratios: gpui::get_gamma_correction_ratios(params.GetGamma()),
            grayscale_enhanced_contrast: grayscale_contrast,
            subpixel_enhanced_contrast: params.GetEnhancedContrast(),
            is_bgr: params.GetPixelGeometry() == DWRITE_PIXEL_GEOMETRY_BGR,
        }
    }
}

pub(super) fn create_legacy_swap_chain(
    factory: &IDXGIFactory1,
    device: &ID3D11Device,
    hwnd: HWND,
    width: u32,
    height: u32,
) -> Result<IDXGISwapChain> {
    let desc = DXGI_SWAP_CHAIN_DESC {
        BufferDesc: DXGI_MODE_DESC {
            Width: width,
            Height: height,
            Format: RENDER_TARGET_FORMAT,
            ..Default::default()
        },
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 1,
        OutputWindow: hwnd,
        Windowed: true.into(),
        SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
        Flags: 0,
    };
    let mut swap_chain = None;
    unsafe {
        factory
            .CreateSwapChain(device, &desc, &mut swap_chain)
            .ok()?
    };
    swap_chain.context("Missing legacy swap chain")
}
