// WIN7/WARP: instance data uses ordinary typed buffers instead of StructuredBuffer.
//
// `StructuredBuffer<T>` (and the `D3D11_RESOURCE_MISC_BUFFER_STRUCTURED` flag that
// backs it) is a Direct3D feature level 11_0 capability. The Windows 7 WARP
// software device tops out at feature level 10_1, so all instance buffers are
// plain R32_UINT typed buffers viewed with `DXGI_FORMAT_R32_UINT` and
// `D3D_SRV_DIMENSION_BUFFER`. This file reinterprets the exact `#[repr(C)]`
// bytes written by Rust (see the compile-time layout asserts in
// `directx_renderer.rs`) as 32-bit words. Integer fields are read directly,
// floats/2-vectors via `asfloat`, signed ints via `asint`.
//
// Include one section after its upstream primitive struct is declared. The
// common loaders are emitted once thanks to the include guard below, so the
// file can be included repeatedly with a different `GPUI_BUFFER_*` macro.
// This is ordinary HLSL; `shaders.hlsl` expands `#include` from embedded text
// at runtime (see `shader_resources` in `directx_renderer.rs`).
#ifndef GPUI_LEGACY_BUFFER_COMMON
#define GPUI_LEGACY_BUFFER_COMMON

// Typed buffers are part of Shader Model 4.1, including original Win7 WARP.
// Register binding is unchanged from the old StructuredBuffer (t1) so
// `set_pipeline_state` in the Rust renderer keeps binding slot 1.
Buffer<uint> instance_words : register(t1);

float2 load_float2(Buffer<uint> words, uint offset) {
    return asfloat(uint2(words[offset + 0u], words[offset + 1u]));
}

Bounds load_Bounds(Buffer<uint> words, uint offset) {
    Bounds value;
    value.origin = load_float2(words, offset + 0u);
    value.size = load_float2(words, offset + 2u);
    return value;
}

Corners load_Corners(Buffer<uint> words, uint offset) {
    Corners value;
    value.top_left = asfloat(words[offset + 0u]);
    value.top_right = asfloat(words[offset + 1u]);
    value.bottom_right = asfloat(words[offset + 2u]);
    value.bottom_left = asfloat(words[offset + 3u]);
    return value;
}

Edges load_Edges(Buffer<uint> words, uint offset) {
    Edges value;
    value.top = asfloat(words[offset + 0u]);
    value.right = asfloat(words[offset + 1u]);
    value.bottom = asfloat(words[offset + 2u]);
    value.left = asfloat(words[offset + 3u]);
    return value;
}

Hsla load_Hsla(Buffer<uint> words, uint offset) {
    Hsla value;
    value.h = asfloat(words[offset + 0u]);
    value.s = asfloat(words[offset + 1u]);
    value.l = asfloat(words[offset + 2u]);
    value.a = asfloat(words[offset + 3u]);
    return value;
}

LinearColorStop load_LinearColorStop(Buffer<uint> words, uint offset) {
    LinearColorStop value;
    value.color = load_Hsla(words, offset + 0u);
    value.percentage = asfloat(words[offset + 4u]);
    return value;
}

Background load_Background(Buffer<uint> words, uint offset) {
    Background value;
    value.tag = words[offset + 0u];
    value.color_space = words[offset + 1u];
    value.solid = load_Hsla(words, offset + 2u);
    value.gradient_angle_or_pattern_height = asfloat(words[offset + 6u]);
    value.colors[0] = load_LinearColorStop(words, offset + 7u);
    value.colors[1] = load_LinearColorStop(words, offset + 12u);
    value.pad = words[offset + 17u];
    return value;
}

AtlasTextureId load_AtlasTextureId(Buffer<uint> words, uint offset) {
    AtlasTextureId value;
    value.index = words[offset + 0u];
    value.kind = words[offset + 1u];
    return value;
}

AtlasBounds load_AtlasBounds(Buffer<uint> words, uint offset) {
    AtlasBounds value;
    value.origin = asint(uint2(words[offset + 0u], words[offset + 1u]));
    value.size = asint(uint2(words[offset + 2u], words[offset + 3u]));
    return value;
}

AtlasTile load_AtlasTile(Buffer<uint> words, uint offset) {
    AtlasTile value;
    value.texture_id = load_AtlasTextureId(words, offset + 0u);
    value.tile_id = words[offset + 2u];
    value.padding = words[offset + 3u];
    value.bounds = load_AtlasBounds(words, offset + 4u);
    return value;
}

// `TransformationMatrix.rotation_scale` is `[[f32; 2]; 2]` stored row-major on
// the Rust side, and `TransformationMatrix::apply` computes
// `x' = m[0][0]*x + m[0][1]*y`, `y' = m[1][0]*x + m[1][1]*y`. HLSL matrices are
// column-major by default, which is what a raw `structured` load used to
// produce. `float2x2(w0, w1, w2, w3)` fills rows, so transpose it afterwards;
// `mul(position, matrix)` then yields exactly the Rust result.
TransformationMatrix load_TransformationMatrix(Buffer<uint> words, uint offset) {
    TransformationMatrix value;
    value.rotation_scale = transpose(float2x2(asfloat(uint4(
        words[offset + 0u],
        words[offset + 1u],
        words[offset + 2u],
        words[offset + 3u]))));
    value.translation = load_float2(words, offset + 4u);
    return value;
}

#endif

#ifdef GPUI_BUFFER_QUADS
// gpui::Quad, 160 bytes / 40 words:
// order 0, border_style 1, bounds 2, content_mask 6, background 10,
// border_color 28, corner_radii 32, border_widths 36.
Quad load_Quad(Buffer<uint> words, uint offset) {
    Quad value;
    value.order = words[offset + 0u];
    value.border_style = words[offset + 1u];
    value.bounds = load_Bounds(words, offset + 2u);
    value.content_mask = load_Bounds(words, offset + 6u);
    value.background = load_Background(words, offset + 10u);
    value.border_color = load_Hsla(words, offset + 28u);
    value.corner_radii = load_Corners(words, offset + 32u);
    value.border_widths = load_Edges(words, offset + 36u);
    return value;
}

Quad read_quads(uint index) {
    return load_Quad(instance_words, index * 40u);
}
#endif

#ifdef GPUI_BUFFER_SHADOWS
// gpui::Shadow, 112 bytes / 28 words:
// order 0, blur_radius 1, bounds 2, corner_radii 6, content_mask 10,
// color 14, element_bounds 18, element_corner_radii 22, inset 26, pad 27.
Shadow load_Shadow(Buffer<uint> words, uint offset) {
    Shadow value;
    value.order = words[offset + 0u];
    value.blur_radius = asfloat(words[offset + 1u]);
    value.bounds = load_Bounds(words, offset + 2u);
    value.corner_radii = load_Corners(words, offset + 6u);
    value.content_mask = load_Bounds(words, offset + 10u);
    value.color = load_Hsla(words, offset + 14u);
    value.element_bounds = load_Bounds(words, offset + 18u);
    value.element_corner_radii = load_Corners(words, offset + 22u);
    value.inset = words[offset + 26u];
    value.pad = words[offset + 27u];
    return value;
}

Shadow read_shadows(uint index) {
    return load_Shadow(instance_words, index * 28u);
}
#endif

#ifdef GPUI_BUFFER_PATH_RASTERIZATION
// directx_renderer::PathRasterizationSprite, 104 bytes / 26 words:
// xy_position 0 (float2), st_position 2 (float2), color 4 (Background),
// bounds 22 (Bounds).
PathRasterizationSprite load_PathRasterizationSprite(Buffer<uint> words, uint offset) {
    PathRasterizationSprite value;
    value.xy_position = load_float2(words, offset + 0u);
    value.st_position = load_float2(words, offset + 2u);
    value.color = load_Background(words, offset + 4u);
    value.bounds = load_Bounds(words, offset + 22u);
    return value;
}

PathRasterizationSprite read_path_rasterization_sprites(uint index) {
    return load_PathRasterizationSprite(instance_words, index * 26u);
}
#endif

#ifdef GPUI_BUFFER_PATH_SPRITES
// directx_renderer::PathSprite, 16 bytes / 4 words: bounds 0 (Bounds).
PathSprite load_PathSprite(Buffer<uint> words, uint offset) {
    PathSprite value;
    value.bounds = load_Bounds(words, offset + 0u);
    return value;
}

PathSprite read_path_sprites(uint index) {
    return load_PathSprite(instance_words, index * 4u);
}
#endif

#ifdef GPUI_BUFFER_UNDERLINES
// gpui::Underline, 64 bytes / 16 words:
// order 0, pad 1, bounds 2, content_mask 6, color 10, thickness 14, wavy 15.
Underline load_Underline(Buffer<uint> words, uint offset) {
    Underline value;
    value.order = words[offset + 0u];
    value.pad = words[offset + 1u];
    value.bounds = load_Bounds(words, offset + 2u);
    value.content_mask = load_Bounds(words, offset + 6u);
    value.color = load_Hsla(words, offset + 10u);
    value.thickness = asfloat(words[offset + 14u]);
    value.wavy = words[offset + 15u];
    return value;
}

Underline read_underlines(uint index) {
    return load_Underline(instance_words, index * 16u);
}
#endif

#ifdef GPUI_BUFFER_MONO_SPRITES
// gpui::MonochromeSprite and gpui::SubpixelSprite, both 112 bytes / 28 words:
// order 0, pad 1, tile 2 (AtlasTile, 8 words), bounds 10, content_mask 14,
// color 18, transformation 22 (TransformationMatrix, 6 words).
MonochromeSprite load_MonochromeSprite(Buffer<uint> words, uint offset) {
    MonochromeSprite value;
    value.order = words[offset + 0u];
    value.pad = words[offset + 1u];
    value.tile = load_AtlasTile(words, offset + 2u);
    value.bounds = load_Bounds(words, offset + 10u);
    value.content_mask = load_Bounds(words, offset + 14u);
    value.color = load_Hsla(words, offset + 18u);
    value.transformation = load_TransformationMatrix(words, offset + 22u);
    return value;
}

MonochromeSprite read_mono_sprites(uint index) {
    return load_MonochromeSprite(instance_words, index * 28u);
}
#endif

#ifdef GPUI_BUFFER_POLY_SPRITES
// gpui::PolychromeSprite, 96 bytes / 24 words:
// order 0, pad 1, tile 2 (AtlasTile, 8 words), grayscale 10, opacity 11,
// bounds 12, content_mask 16, corner_radii 20.
PolychromeSprite load_PolychromeSprite(Buffer<uint> words, uint offset) {
    PolychromeSprite value;
    value.order = words[offset + 0u];
    value.pad = words[offset + 1u];
    value.tile = load_AtlasTile(words, offset + 2u);
    value.grayscale = words[offset + 10u];
    value.opacity = asfloat(words[offset + 11u]);
    value.bounds = load_Bounds(words, offset + 12u);
    value.content_mask = load_Bounds(words, offset + 16u);
    value.corner_radii = load_Corners(words, offset + 20u);
    return value;
}

PolychromeSprite read_poly_sprites(uint index) {
    return load_PolychromeSprite(instance_words, index * 24u);
}
#endif
