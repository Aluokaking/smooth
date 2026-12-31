// SPDX-License-Identifier: (MIT OR Apache-2.0) AND MIT
// SPDX-FileCopyrightText: 2026 Smooth contributors
// SPDX-FileCopyrightText: Copyright (c) 2026 wynter-yaxley and Atrium Desktop contributors
//
// Smooth's renderer code is MIT OR Apache-2.0. The adapted glass shader remains under MIT.
// Adapted from Atrium Desktop (https://github.com/wynter-yaxley/atrium-desktop).
// From 2026-12-27 to 2026-12-29 this fork integrated the shader with Smooth's D3D11/DXGI
// backdrop and reduced colour fringing. See LICENSE-ATRIUM in this crate or the root NOTICE.md.

//! Hardware-accelerated Direct3D 11 Atrium-style Liquid Glass renderer with
//! live per-monitor DXGI Desktop Duplication backdrop capture and automatic
//! wallpaper fallback.
use crate::glass::Shape;
use crate::painter::Bitmap;
use smooth_shapes::color::Color;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::{HMODULE, RECT};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::WinRT::Composition::ICompositorInterop;
use windows::UI::Composition::*;

#[link(name = "d3dcompiler")]
extern "system" {
    fn D3DCompile(
        psrcdata: *const c_void,
        srcdatasize: usize,
        psourcename: *const u8,
        pdefines: *const c_void,
        pinclude: *const c_void,
        pentrypoint: *const u8,
        ptarget: *const u8,
        flags1: u32,
        flags2: u32,
        ppcode: *mut Option<ID3DBlob>,
        pperrormsgs: *mut Option<ID3DBlob>,
    ) -> HRESULT;
}

const VS_SRC: &str = r#"
struct VSOut {
    float4 pos : SV_Position;
    float2 uv  : TEXCOORD0;
};
VSOut main(uint id : SV_VertexID) {
    VSOut o;
    float2 uv = float2((id << 1) & 2, id & 2);
    o.uv = uv;
    o.pos = float4(uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
    return o;
}
"#;

// Atrium-style Liquid Glass pixel shader (MIT-licensed math adapted from Atrium Desktop):
// quartic continuous superellipse SDF, circular lens cross-section refraction,
// RGB chromatic dispersion, 5-tap mip-filtered backdrop blur, macOS vibrancy boost,
// adaptive tint, directional Fresnel rim highlight, inner glow, top sheen, and bevel depth.
const GLASS_PS_SRC: &str = r#"
Texture2D<float4> Bg : register(t0);
SamplerState Linear : register(s0);

cbuffer GlassParams : register(b0) {
    float2 RectPos;      // island top-left in overlay physical px
    float2 RectSize;     // island width, height in physical px
    float2 OverlaySize;  // monitor/overlay width, height in physical px
    float  Radius;       // corner radius in px
    float  Edge;         // width of the refracting rim in px
    float  Refract;      // max sample displacement in px
    float  Dispersion;   // relative RGB channel spread of refraction
    float  BlurLod;      // mip level used for blurred backdrop
    float  BlurMix;      // 0 = sharp refractive backdrop, 1 = fully frosted
    float4 Tint;         // rgb = tint colour, a = tintMix (0..1)
    float  Highlight;    // specular rim & vibrancy strength
    float  Dark;         // 1.0 = dark theme, 0.0 = light theme
    float2 LightDir;     // unit vector pointing towards the light
    float4 Optics;       // DIP short side, pixels per DIP, reserved
};

struct VSOut {
    float4 pos : SV_Position;
    float2 uv  : TEXCOORD0;
};

float2 cornerProfile(float2 b, float r) {
    r = clamp(r, 0.0, min(b.x, b.y));
    float reach = min(r * 1.6, min(b.x, b.y));
    float v = 1.0 - 0.2928932188134525 * r / max(reach, 1e-12);
    float v2 = v * v;
    float a = (abs(b.x - b.y) < 0.5 && abs(r - b.x) < 0.5)
        ? 0.0
        : max(0.02, (2.0 * v2 * v2 - v2) / max(1.0 - v2, 1e-12));
    return float2(reach, a);
}

float cornerEdge(float2 q, float2 profile) {
    float r = profile.x, a = profile.y;
    if (r <= 0.0 || min(q.x, q.y) <= 0.0)
        return max(q.x, q.y) - r;
    float2 v = q / r, v2 = v * v;
    float2 den = a + (1.0 - a) * v2;
    float2 derivative = 2.0 * v * v2 * (2.0 * a + (1.0 - a) * v2) / (den * den);
    return (dot(v2 * v2 / den, 1.0) - 1.0) * r / max(length(derivative), 1e-12);
}

float sdCorner(float2 q, float r, float a) {
    if (min(q.x, q.y) <= 0.0)
        return max(q.x, q.y) - r;
    if (r <= 0.0)
        return length(q);
    float n = length(q);
    float2 v, derivative;
    [unroll] for (int i = 0; i < 2; ++i) {
        v = q / n;
        float2 v2 = v * v;
        float2 den = a + (1.0 - a) * v2;
        float2 f = v2 * v2 / den;
        derivative = 2.0 * v * v2 * (2.0 * a + (1.0 - a) * v2) / (den * den);
        n *= 1.0 + (f.x + f.y - 1.0) / max(dot(v, derivative), 1e-12);
    }
    return (n - r) * dot(v, derivative) / max(length(derivative), 1e-12);
}

float sdRoundRect(float2 p, float2 b, float r, bool edge) {
    float2 profile = cornerProfile(b, r);
    float2 q = abs(p) - b + profile.x;
    return edge ? cornerEdge(q, profile) : sdCorner(q, profile.x, profile.y);
}

float3 bg(float2 screenPx, float lod) {
    float2 uv = clamp(screenPx / max(OverlaySize, float2(1.0, 1.0)), float2(0.0005, 0.0005), float2(0.9995, 0.9995));
    return Bg.SampleLevel(Linear, uv, lod).rgb;
}

float3 blurredLod(float2 screenPx, float lod) {
    float s = exp2(lod) * 0.75;
    float3 c = bg(screenPx, lod) * 0.40;
    c += bg(screenPx + float2(s, 0.0), lod) * 0.15;
    c += bg(screenPx - float2(s, 0.0), lod) * 0.15;
    c += bg(screenPx + float2(0.0, s), lod) * 0.15;
    c += bg(screenPx - float2(0.0, s), lod) * 0.15;
    return c;
}

float chroma(float3 c) {
    return max(c.r, max(c.g, c.b)) - min(c.r, min(c.g, c.b));
}

float3 refractedDetail(float2 pos, float2 normal, float bend, float lod) {
    float3 detail = bg(pos, lod);
    // Keep dispersion subpixel even at high DPI. Fade it out on steep
    // transitions (e.g. white glyphs) without desaturating the backdrop.
    // Neutral strokes need no channel separation in either contrast polarity.
    float split = min(bend * Dispersion, 0.5) * smoothstep(0.025, 0.16, chroma(detail));
    if (split > 0.0) {
        float2 delta = normal * split;
        float2 fringe = float2(bg(pos - delta, lod).r, bg(pos + delta, lod).b) - detail.rb;
        float contrast = max(abs(fringe.x), abs(fringe.y));
        detail.rb += fringe * (1.0 - smoothstep(0.0, 0.12, contrast));
    }
    return detail;
}

float4 main(VSOut i) : SV_Target {
    // Swap chain is padded by 2px on each side so the outer AA ramp never clips against buffer edges.
    const float PAD = 2.0;
    float2 localPx = i.uv * (RectSize + PAD * 2.0) - PAD;
    float2 halfSize = max(RectSize * 0.5, float2(1.0, 1.0));
    float2 p = localPx - halfSize;
    float r = min(Radius, min(halfSize.x, halfSize.y));

    float d = sdRoundRect(p, halfSize, r, false);
    if (d > 2.2) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    // 4x Rotated-Grid Supersampling (RGSS) for smooth, angle-invariant silhouette AA and optical rim.
    float cov = 1.0;
    float rimLine = 0.0;
    float outline = 0.0;
    if (d > -4.0 * Optics.y) {
        const float2 RGSS[4] = {
            float2(-0.125, -0.375),
            float2( 0.375, -0.125),
            float2(-0.375,  0.125),
            float2( 0.125,  0.375)
        };
        float covSum = 0.0;
        float rimSum = 0.0;
        [unroll] for (int k = 0; k < 4; ++k) {
            float dk = sdRoundRect(p + RGSS[k], halfSize, r, true);
            float ck = smoothstep(0.60, -0.60, dk);
            covSum += ck;
            float depthK = max(-dk, 0.0) / Optics.y; // DIP rim, physical-pixel coverage
            outline += ck * (1.0 - smoothstep(0.12, 1.32, depthK));
            float outerSoft = smoothstep(0.0, 0.90, depthK);
            float innerFade = 1.0 - smoothstep(0.90, 2.85, depthK);
            float edgeTouch = 1.0 - smoothstep(0.0, 1.65, depthK);
            rimSum += (0.24 * edgeTouch + 0.76 * outerSoft * innerFade) * ck;
        }
        cov = covSum * 0.25;
        if (cov <= 0.001) {
            return float4(0.0, 0.0, 0.0, 0.0);
        }
        rimLine = rimSum / covSum;
        outline /= covSum;
    }

    // SDF surface normal via central differences
    const float e = 1.0;
    float2 g = float2(
        sdRoundRect(p + float2(e, 0.0), halfSize, r, false) - sdRoundRect(p - float2(e, 0.0), halfSize, r, false),
        sdRoundRect(p + float2(0.0, e), halfSize, r, false) - sdRoundRect(p - float2(0.0, e), halfSize, r, false)
    );
    float gl = length(g);
    float2 n = gl > 1e-5 ? g / gl : float2(0.0, 0.0);

    // Circular lens cross-section refraction
    float depth = max(-d, 0.0);
    float effEdge = min(Edge, min(halfSize.x, halfSize.y));
    float t = saturate(1.0 - depth / max(effEdge, 1.0));
    float profile = 1.0 - sqrt(saturate(1.0 - t * t));
    float bend = Refract * profile;
    float2 samplePx = RectPos + localPx - n * bend;

    // The bevel compresses the backdrop most where it bends furthest.
    // Prefilter just this band, fading back to full detail in the interior.
    float panelFactor = smoothstep(110.0, 240.0, Optics.x);
    float rimToCenter = smoothstep(0.0, max(effEdge * 1.15, 1.0), depth);
    float detailLod = (1.0 - rimToCenter) * lerp(1.5, 2.75, smoothstep(0.0, effEdge * 0.5, bend));
    float3 detail = refractedDetail(samplePx, n, bend, detailLod);

    // A shared five-tap sample keeps the diffuse layer colour-coherent.
    // Large reading panels get extra frost while pills retain clear centres.
    float effLod = lerp(max(BlurLod, 3.25), BlurLod + panelFactor * 1.35, rimToCenter);
    float centerMix = lerp(BlurMix, max(BlurMix, 0.96), panelFactor);
    float rimMix = lerp(0.48, 0.82, BlurMix);
    float effBlurMix = lerp(rimMix, centerMix, rimToCenter);
    float3 diffuse = blurredLod(samplePx, effLod);
    if (Dark < 0.5) {
        // Soften fine ink under the controls without losing the colour of
        // broader shapes. Both samples are already needed for the bevel.
        float paper = smoothstep(0.49, 0.86, dot(diffuse, float3(0.2126, 0.7152, 0.0722)));
        float ink = (1.0 - smoothstep(0.035, 0.18, chroma(diffuse))) * paper;
        effBlurMix = lerp(effBlurMix, max(effBlurMix, 0.88), ink * smoothstep(0.02, 0.65, rimToCenter));
    }
    float3 col = lerp(detail, diffuse, effBlurMix);

    // Vibrancy boost (macOS / Atrium feel) before tint
    float luma = dot(col, float3(0.2126, 0.7152, 0.0722));
    float lift = Dark > 0.5 ? 0.04 : 0.012;
    col = lerp(luma.xxx, col, 1.0 + 0.24 * Highlight) * (1.0 + lift * Highlight);

    // Adaptive glass tint (slightly deeper inside large reading panels for clean text contrast)
    float effTint = saturate(Tint.a + panelFactor * (Dark > 0.5 ? 0.24 : 0.16) * rimToCenter);
    float3 tint = Tint.rgb;
    if (Dark < 0.5) {
        // Keep paper and ink neutral. Let coloured backdrops retain the cool
        // glass tint, with a light floor under dark labels over deep colours.
        float white = dot(tint, float3(0.2126, 0.7152, 0.0722));
        tint = lerp(white.xxx, tint, smoothstep(0.005, 0.09, chroma(col)));
        effTint = max(effTint, 0.67 * (1.0 - smoothstep(0.0, 0.72, luma)) * rimToCenter);
    }
    col = lerp(col, tint, effTint);

    // Directional Fresnel specular rim, soft inner glow, and subtle top sheen
    float lit = saturate(dot(n, LightDir));
    float back = saturate(dot(n, -LightDir));
    float glow = saturate(1.0 - depth / max(effEdge * 1.6, 1.0));
    col += Highlight * rimLine * (0.18 + 0.72 * lit + 0.28 * back);
    col += Highlight * glow * glow * lit * (Dark > 0.5 ? 0.16 : 0.085);

    float sheen = saturate(1.0 - localPx.y / max(RectSize.y, 1.0));
    col += Highlight * (Dark > 0.5 ? 0.045 : 0.025) * sheen * sheen;

    // Subtle bevel shade on dark/translucent glass
    float band = smoothstep(0.0, effEdge * 0.5, depth) * (1.0 - smoothstep(effEdge * 0.5, effEdge * 1.3, depth));
    float colLuma = dot(saturate(col), float3(0.2126, 0.7152, 0.0722));
    float shadeWeight = 0.03 * (1.0 - smoothstep(0.50, 0.88, colLuma)) * (1.0 - 0.75 * Tint.a);
    col *= 1.0 - shadeWeight * band * (1.0 - lit);

    // A narrow contact line outside the white reflection survives even
    // against pure white, where an additive highlight alone disappears.
    if (Dark < 0.5) {
        col = saturate(col) * (1.0 - outline * (0.145 + 0.045 * back) - band * 0.026);
    }
    return float4(saturate(col) * cov, cov);
}
"#;

#[repr(C)]
#[derive(Clone, Copy)]
struct GlassCb {
    rect_pos: [f32; 2],
    rect_size: [f32; 2],
    overlay_size: [f32; 2],
    radius: f32,
    edge: f32,
    refract: f32,
    dispersion: f32,
    blur_lod: f32,
    blur_mix: f32,
    tint: [f32; 4],
    highlight: f32,
    dark: f32,
    light_dir: [f32; 2],
    optics: [f32; 4],
}

fn optics(w: f32, h: f32, scale: f32) -> [f32; 4] {
    let scale = scale.max(0.5);
    [w.min(h) / scale, scale, 0., 0.]
}

/// Material parameters passed into the Atrium-style Liquid Glass shader.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiquidParams {
    pub frosted: bool,
    /// Refraction displacement at the rim in DIPs (Atrium default: 30.0).
    pub refraction: f32,
    /// Refracting rim width in DIPs (Atrium default: 24.0).
    pub edge: f32,
    /// Fraction of the bend used for each outer channel, capped at half a pixel in the shader.
    pub dispersion: f32,
    /// Mip blur level (0..5.5).
    pub blur_lod: f32,
    /// 0 = crystal-clear liquid, 1 = fully frosted.
    pub blur_mix: f32,
    /// Tint colour RGB.
    pub tint_rgb: [f32; 3],
    /// Tint opacity mix (0..1).
    pub tint_mix: f32,
    /// Specular rim highlight & vibrancy strength (Atrium default: 0.80).
    pub highlight: f32,
    pub dark: bool,
}

impl LiquidParams {
    // Keep normal displacements linear. Approach the 96 px sampling limit
    // smoothly so the top of the slider still works on high-DPI screens.
    fn refraction_px(&self, scale: f32) -> f32 {
        let px = self.refraction.max(0.0) * scale;
        if px <= 64.0 {
            return px;
        }
        let excess = px - 64.0;
        64.0 + excess / (1.0 + excess / 32.0)
    }

    /// Keep text legible even when the 56 DIP search field is too short to get
    /// the panel shader's extra diffusion. The rim still samples the live desktop.
    pub fn spotlight(mut self) -> Self {
        self.edge = 16.0;
        self.refraction *= 0.65;
        self.dispersion *= 0.42;
        self.blur_mix = self.blur_mix.max(if self.dark { 0.91 } else { 0.975 });
        self.blur_lod = self.blur_lod.max(if self.dark { 3.5 } else { 4.0 });
        self.tint_mix = 0.32 + self.tint_mix * 0.56;
        self.highlight *= if self.dark { 0.72 } else { 0.83 };
        self
    }

    /// Build Atrium-inspired Liquid or Frosted parameters from Smooth's theme, tint (0.3..0.95), and refraction (0..60).
    pub fn from_look(dark: bool, frosted: bool, tint: f32, refraction: f32, accent: Color) -> Self {
        let tint_norm = ((tint - 0.3) / 0.65).clamp(0.0, 1.0);
        // Subtle tint base: cool dark crystal in dark mode, luminous frosted white in light mode.
        let base_rgb = if dark {
            let b = Color { r: 0.08, g: 0.09, b: 0.12, a: 1.0 }.mix(accent, 0.08);
            [b.r, b.g, b.b]
        } else {
            let b = Color { r: 0.96, g: 0.97, b: 0.99, a: 1.0 }.mix(accent, 0.06);
            [b.r, b.g, b.b]
        };

        if frosted {
            Self {
                frosted: true,
                refraction: (refraction * 0.45).clamp(0.0, 28.0),
                edge: 20.0,
                dispersion: 0.024,
                blur_lod: 3.4,
                blur_mix: 0.88,
                tint_rgb: base_rgb,
                tint_mix: if dark { 0.16 + tint_norm * 0.40 } else { 0.22 + tint_norm * 0.38 },
                highlight: if dark { 0.68 } else { 0.78 },
                dark,
            }
        } else {
            // Keep the 24 DIP circular lens independent of the subtle colour spread.
            Self {
                frosted: false,
                refraction: refraction.clamp(0.0, 60.0),
                edge: 24.0,
                dispersion: 0.06,
                blur_lod: 2.3,
                blur_mix: 0.28,
                tint_rgb: base_rgb,
                tint_mix: if dark { 0.06 + tint_norm * 0.28 } else { 0.08 + tint_norm * 0.26 },
                highlight: if dark { 0.82 } else { 0.90 },
                dark,
            }
        }
    }
}

/// Monitor geometry used to locate the matching DXGI output for live desktop duplication.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonitorRect {
    pub id: isize,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

fn compile_shader(src: &str, entry: &[u8], target: &[u8]) -> Result<Vec<u8>> {
    let mut blob: Option<ID3DBlob> = None;
    let mut err: Option<ID3DBlob> = None;
    let hr = unsafe {
        D3DCompile(src.as_ptr() as *const c_void, src.len(), c"liquid_glass.hlsl".as_ptr().cast(), std::ptr::null(), std::ptr::null(), entry.as_ptr(), target.as_ptr(), 0, 0, &mut blob, &mut err)
    };
    if hr.is_err() {
        return Err(Error::from_hresult(hr));
    }
    let blob = blob.ok_or_else(Error::empty)?;
    unsafe {
        let bytes = std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize());
        Ok(bytes.to_vec())
    }
}

fn make_buffer(dev: &ID3D11Device, bytes: usize) -> Result<ID3D11Buffer> {
    let desc = D3D11_BUFFER_DESC { ByteWidth: bytes as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
    let mut buf = None;
    unsafe { dev.CreateBuffer(&desc, None, Some(&mut buf))? };
    buf.ok_or_else(Error::empty)
}

fn make_mip_texture(dev: &ID3D11Device, w: u32, h: u32) -> Result<(ID3D11Texture2D, ID3D11ShaderResourceView)> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: w.max(4),
        Height: h.max(4),
        MipLevels: 0, // full mip chain for Atrium's mip-based blur
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
        MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
        ..Default::default()
    };
    let mut tex = None;
    unsafe { dev.CreateTexture2D(&desc, None, Some(&mut tex))? };
    let tex = tex.ok_or_else(Error::empty)?;
    let srv_desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        ViewDimension: D3D11_SRV_DIMENSION_TEXTURE2D,
        Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_SRV { MostDetailedMip: 0, MipLevels: u32::MAX } },
    };
    let mut srv = None;
    unsafe { dev.CreateShaderResourceView(&tex, Some(&srv_desc), Some(&mut srv))? };
    Ok((tex, srv.ok_or_else(Error::empty)?))
}

type Bounds = [i32; 4];

fn intersection(a: Bounds, b: Bounds) -> Option<Bounds> {
    let r = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    (r[0] < r[2] && r[1] < r[3]).then_some(r)
}

// A successful acquire may only carry cursor position or shape. Its resource
// still has to be released, but contains no new desktop pixels.
fn desktop_changed(info: &DXGI_OUTDUPL_FRAME_INFO) -> bool {
    info.AccumulatedFrames != 0 && info.LastPresentTime != 0
}

/// DXGI can go silent indefinitely after an off-panel update. Keep mip zero
/// current while its frame is owned, and defer filtering until an affected
/// lens is visible. A bounded list avoids growing with an offscreen video.
#[derive(Default)]
struct Unfiltered(Vec<Bounds>);
impl Unfiltered {
    fn record(&mut self, dirty: &[Bounds]) {
        for &r in dirty {
            if self.0.iter().any(|&b| intersection(b, r) == Some(r)) {
                continue;
            }
            if self.0.len() == 64 {
                let b = &mut self.0[0];
                *b = [b[0].min(r[0]), b[1].min(r[1]), b[2].max(r[2]), b[3].max(r[3])];
            } else {
                self.0.push(r)
            }
        }
    }
    fn intersects(&self, r: Bounds) -> bool {
        self.0.iter().any(|&b| intersection(b, r).is_some())
    }
    fn expose(&mut self, watch: &[Bounds], dirty: &mut Vec<Bounds>) -> bool {
        if !watch.iter().any(|&r| self.intersects(r)) {
            return false;
        }
        std::mem::swap(dirty, &mut self.0);
        self.0.clear();
        true
    }
}

#[derive(Default)]
struct FrameMetadata {
    moves: Vec<DXGI_OUTDUPL_MOVE_RECT>,
    dirty: Vec<RECT>,
}

impl FrameMetadata {
    unsafe fn collect(&mut self, dupl: &IDXGIOutputDuplication, info: &DXGI_OUTDUPL_FRAME_INFO, full: Bounds, out: &mut Vec<Bounds>) -> bool {
        out.clear();
        let meta = info.TotalMetadataBufferSize as usize;
        if meta == 0 {
            out.push(full);
            return true;
        }
        let move_cap = meta.div_ceil(std::mem::size_of::<DXGI_OUTDUPL_MOVE_RECT>()).max(1);
        self.moves.resize(move_cap, DXGI_OUTDUPL_MOVE_RECT::default());
        let mut move_bytes = 0u32;
        if dupl.GetFrameMoveRects((self.moves.len() * std::mem::size_of::<DXGI_OUTDUPL_MOVE_RECT>()) as u32, self.moves.as_mut_ptr(), &mut move_bytes).is_err() {
            return false;
        }
        let move_count = move_bytes as usize / std::mem::size_of::<DXGI_OUTDUPL_MOVE_RECT>();
        for mv in &self.moves[..move_count] {
            let d = mv.DestinationRect;
            if let Some(r) = intersection([d.left, d.top, d.right, d.bottom], full) {
                out.push(r);
            }
        }
        let dirty_cap = meta.div_ceil(std::mem::size_of::<RECT>()).max(1);
        self.dirty.resize(dirty_cap, RECT::default());
        let mut dirty_bytes = 0u32;
        if dupl.GetFrameDirtyRects((self.dirty.len() * std::mem::size_of::<RECT>()) as u32, self.dirty.as_mut_ptr(), &mut dirty_bytes).is_err() {
            return false;
        }
        let dirty_count = dirty_bytes as usize / std::mem::size_of::<RECT>();
        for d in &self.dirty[..dirty_count] {
            if let Some(r) = intersection([d.left, d.top, d.right, d.bottom], full) {
                out.push(r);
            }
        }
        true
    }
}

struct MonitorBackdrop {
    w: u32,
    h: u32,
    tex: ID3D11Texture2D,
    srv: ID3D11ShaderResourceView,
    dupl: Option<IDXGIOutputDuplication>,
    next_retry: Option<Instant>,
    has_live: bool,
    last_wall: Option<Weak<Bitmap>>,
    frame_seq: u64,
    last_dirty: Vec<Bounds>,
    pending: Vec<Bounds>,
    unfiltered: Unfiltered,
    meta: FrameMetadata,
}

pub struct LiquidGpu {
    generation: u64,
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    adapter: IDXGIAdapter,
    factory: IDXGIFactory2,
    vs: ID3D11VertexShader,
    glass_ps: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
    glass_cb: ID3D11Buffer,
    monitors: HashMap<isize, MonitorBackdrop>,
}

thread_local! {
    static RETRY: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
    static SHARED_GPU: RefCell<Option<Rc<RefCell<LiquidGpu>>>> = const { RefCell::new(None) };
}

impl LiquidGpu {
    /// Obtain the shared hardware D3D11 Liquid Glass renderer on this UI thread.
    pub fn shared() -> Result<Rc<RefCell<Self>>> {
        SHARED_GPU.with(|cell| {
            let mut slot = cell.borrow_mut();
            if let Some(g) = slot.as_ref() {
                if let Ok(guard) = g.try_borrow() {
                    if unsafe { guard.device.GetDeviceRemovedReason().is_ok() } {
                        return Ok(g.clone());
                    }
                } else {
                    return Ok(g.clone());
                }
            }
            // A removed device can take seconds to return. Share the cooldown
            // across all monitors and never hand a removed device back.
            *slot = None;
            if RETRY.get().is_some_and(|t| Instant::now() < t) {
                return Err(Error::empty());
            }
            let fresh = Rc::new(RefCell::new(Self::new().inspect_err(|_| RETRY.set(Some(Instant::now() + Duration::from_secs(2))))?));
            RETRY.set(None);
            *slot = Some(fresh.clone());
            Ok(fresh)
        })
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }
    /// Release duplication and D3D objects on the UI thread before Windows
    /// begins process teardown. DXGI cannot safely run from a TLS destructor.
    pub fn shutdown() {
        SHARED_GPU.with(|slot| drop(slot.take()));
        RETRY.set(None);
    }

    /// Release desktop duplication while the overlay is hidden. Keep the sequence
    /// number so a newly acquired frame invalidates the previous lenses.
    pub fn pause_monitor(&mut self, id: isize) {
        if let Some(m) = self.monitors.get_mut(&id) {
            m.dupl = None;
            m.has_live = false;
            m.unfiltered.0.clear();
        }
    }

    /// Drop cached monitor captures on display change or device reset.
    pub fn reset_captures() {
        SHARED_GPU.with(|cell| {
            if let Some(g) = cell.borrow().as_ref() {
                if let Ok(mut gpu) = g.try_borrow_mut() {
                    gpu.monitors.clear();
                    gpu.generation = gpu.generation.wrapping_add(1);
                }
            }
        });
    }

    fn new() -> Result<Self> {
        unsafe {
            let mut dev = None;
            let mut ctx = None;
            let mut last = Error::empty();
            for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
                match D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx)) {
                    Ok(()) => break,
                    Err(e) => last = e,
                }
            }
            let device = dev.ok_or(last)?;
            let ctx = ctx.ok_or_else(Error::empty)?;
            let dxgi: IDXGIDevice = device.cast()?;
            // Keep UI backdrop composition responsive even when background GPU compute (e.g., mining) saturates the GPU.
            let _ = dxgi.SetGPUThreadPriority(7);
            let adapter = dxgi.GetAdapter()?;
            let factory: IDXGIFactory2 = adapter.GetParent()?;

            let vs_bc = compile_shader(VS_SRC, b"main\0", b"vs_5_0\0")?;
            let ps_bc = compile_shader(GLASS_PS_SRC, b"main\0", b"ps_5_0\0")?;
            let mut vs = None;
            let mut glass_ps = None;
            device.CreateVertexShader(&vs_bc, None, Some(&mut vs))?;
            device.CreatePixelShader(&ps_bc, None, Some(&mut glass_ps))?;

            let samp_desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MinLOD: 0.0,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            let mut sampler = None;
            device.CreateSamplerState(&samp_desc, Some(&mut sampler))?;

            let glass_cb = make_buffer(&device, std::mem::size_of::<GlassCb>())?;

            Ok(Self {
                generation: 1,
                device,
                ctx,
                adapter,
                factory,
                vs: vs.ok_or_else(Error::empty)?,
                glass_ps: glass_ps.ok_or_else(Error::empty)?,
                sampler: sampler.ok_or_else(Error::empty)?,
                glass_cb,
                monitors: HashMap::new(),
            })
        }
    }

    fn create_duplication(&self, mon: MonitorRect) -> Option<IDXGIOutputDuplication> {
        unsafe {
            let mut idx = 0;
            let mut matched: Option<IDXGIOutput> = None;
            while let Ok(out) = self.adapter.EnumOutputs(idx) {
                idx += 1;
                if let Ok(desc) = out.GetDesc() {
                    let r: RECT = desc.DesktopCoordinates;
                    let id_hit = desc.Monitor.0 as isize == mon.id;
                    let rect_hit = r.left == mon.x && r.top == mon.y && (r.right - r.left) == mon.w && (r.bottom - r.top) == mon.h;
                    if id_hit || rect_hit {
                        matched = Some(out);
                        break;
                    }
                }
            }
            let out = matched?;
            if let Ok(o5) = out.cast::<IDXGIOutput5>() {
                let formats = [DXGI_FORMAT_B8G8R8A8_UNORM];
                if let Ok(dupl) = o5.DuplicateOutput1(&self.device, 0, &formats) {
                    return Some(dupl);
                }
            }
            out.cast::<IDXGIOutput1>().ok()?.DuplicateOutput(&self.device).ok()
        }
    }

    /// Poll DXGI Desktop Duplication for `mon` (non-blocking) and fall back to `wall` when
    /// live capture is unavailable. Returns the current backdrop sequence number.
    pub fn poll_monitor(&mut self, mon: MonitorRect, wall: Option<&Rc<Bitmap>>, now: Instant, watch: &[Bounds]) -> Result<(u64, bool)> {
        let want_w = (mon.w.max(4)) as u32;
        let want_h = (mon.h.max(4)) as u32;

        if watch.is_empty() {
            self.pause_monitor(mon.id);
            return Ok((self.frame_seq(mon.id), false));
        }
        // Keep a smaller wallpaper texture across retries and timeouts. Resize
        // only when live pixels actually arrive, preserving the sequence number.
        if let std::collections::hash_map::Entry::Vacant(slot) = self.monitors.entry(mon.id) {
            let (tex, srv) = make_mip_texture(&self.device, want_w, want_h)?;
            slot.insert(MonitorBackdrop {
                w: want_w,
                h: want_h,
                tex,
                srv,
                dupl: None,
                next_retry: None,
                has_live: false,
                last_wall: None,
                frame_seq: 0,
                last_dirty: Vec::new(),
                pending: Vec::new(),
                unfiltered: Unfiltered::default(),
                meta: FrameMetadata::default(),
            });
        }

        // Try creating duplication if missing and retry cooldown elapsed.
        let try_create = {
            let entry = self.monitors.get(&mon.id).unwrap();
            entry.dupl.is_none() && entry.next_retry.is_none_or(|t| now >= t)
        };
        if try_create {
            let created = self.create_duplication(mon);
            let entry = self.monitors.get_mut(&mon.id).unwrap();
            if created.is_some() {
                entry.dupl = created;
                entry.next_retry = None;
                entry.has_live = false;
                entry.unfiltered.0.clear();
            } else {
                entry.next_retry = Some(now + Duration::from_secs(2));
            }
        }

        let entry = self.monitors.get_mut(&mon.id).unwrap();
        let mut drop_dupl = false;
        if let Some(dupl) = &entry.dupl {
            unsafe {
                let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
                let mut resource: Option<IDXGIResource> = None;
                match dupl.AcquireNextFrame(0, &mut info, &mut resource) {
                    Ok(()) => {
                        if let Some(res) = resource.filter(|_| desktop_changed(&info)) {
                            if let Ok(src_tex) = res.cast::<ID3D11Texture2D>() {
                                if (entry.w, entry.h) != (want_w, want_h) {
                                    let resized = make_mip_texture(&self.device, want_w, want_h).inspect_err(|_| {
                                        let _ = dupl.ReleaseFrame();
                                    })?;
                                    (entry.tex, entry.srv) = resized;
                                    (entry.w, entry.h) = (want_w, want_h);
                                    entry.has_live = false;
                                }
                                let mut sdesc = D3D11_TEXTURE2D_DESC::default();
                                src_tex.GetDesc(&mut sdesc);
                                let cw = sdesc.Width.min(entry.w);
                                let ch = sdesc.Height.min(entry.h);
                                if cw > 0 && ch > 0 {
                                    let full = [0, 0, cw as i32, ch as i32];
                                    let copy_full = !entry.has_live || !entry.meta.collect(dupl, &info, full, &mut entry.pending);
                                    if copy_full {
                                        entry.pending.clear();
                                        entry.pending.push(full);
                                    }
                                    for &[l, t, r, b] in &entry.pending {
                                        let region = D3D11_BOX { left: l as u32, top: t as u32, front: 0, right: r as u32, bottom: b as u32, back: 1 };
                                        self.ctx.CopySubresourceRegion(&entry.tex, 0, l as u32, t as u32, 0, &src_tex, 0, Some(&region));
                                    }
                                    entry.unfiltered.record(&entry.pending);
                                    entry.has_live = true;
                                    entry.last_wall = None;
                                }
                            } else {
                                drop_dupl = true;
                            }
                        }
                        let _ = dupl.ReleaseFrame();
                    }
                    Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {
                        // Pending mip updates can still be exposed below.
                    }
                    Err(_) => {
                        drop_dupl = true;
                    }
                }
            }
        }
        if drop_dupl {
            entry.dupl = None;
            entry.has_live = false;
            entry.unfiltered.0.clear();
            entry.next_retry = Some(now + Duration::from_millis(1500));
        }

        // Also run on a timeout or cursor-only frame. No need to reacquire
        // duplication or wait for the next change on a static desktop.
        if entry.has_live && entry.unfiltered.expose(watch, &mut entry.last_dirty) {
            unsafe { self.ctx.GenerateMips(&entry.srv) };
            entry.frame_seq = entry.frame_seq.wrapping_add(1).max(1);
        }

        // Fallback to wallpaper bitmap if no live desktop frame has been captured yet.
        if !entry.has_live {
            if let Some(wall) = wall.filter(|w| w.w >= 4 && w.h >= 4) {
                let same_wall = entry.last_wall.as_ref().and_then(Weak::upgrade).is_some_and(|w| Rc::ptr_eq(&w, wall));
                if !same_wall || entry.frame_seq == 0 {
                    // Reallocate mip texture if wallpaper dimensions differ from monitor size.
                    if entry.w != wall.w || entry.h != wall.h {
                        if let Ok((tex, srv)) = make_mip_texture(&self.device, wall.w, wall.h) {
                            entry.tex = tex;
                            entry.srv = srv;
                            entry.w = wall.w;
                            entry.h = wall.h;
                        }
                    }
                    let needed = (wall.w as usize).saturating_mul(wall.h as usize).saturating_mul(4);
                    if entry.w == wall.w && entry.h == wall.h && wall.bgra.len() >= needed {
                        unsafe {
                            self.ctx.UpdateSubresource(&entry.tex, 0, None, wall.bgra.as_ptr() as *const c_void, wall.w * 4, 0);
                            self.ctx.GenerateMips(&entry.srv);
                        }
                        entry.last_dirty.clear();
                        entry.last_wall = Some(Rc::downgrade(wall));
                        entry.frame_seq = entry.frame_seq.wrapping_add(1).max(1);
                    }
                }
            }
        }

        Ok((entry.frame_seq, entry.has_live))
    }

    pub fn unfiltered(&self, monitor_id: isize, rect: Bounds) -> bool {
        self.monitors.get(&monitor_id).is_some_and(|m| m.unfiltered.intersects(rect))
    }

    pub fn intersects_dirty(&self, monitor_id: isize, rect: Bounds) -> bool {
        self.monitors.get(&monitor_id).is_none_or(|m| m.last_dirty.is_empty() || m.last_dirty.iter().any(|&r| intersection(r, rect).is_some()))
    }

    pub fn frame_seq(&self, monitor_id: isize) -> u64 {
        self.monitors.get(&monitor_id).map_or(0, |m| m.frame_seq)
    }

    fn backdrop_srv(&self, monitor_id: isize) -> Option<ID3D11ShaderResourceView> {
        self.monitors.get(&monitor_id).filter(|m| m.frame_seq > 0).map(|m| m.srv.clone())
    }
}

/// One GPU swapchain surface bound to a single Smooth `Glass` piece.
pub struct GpuLens {
    gpu: Rc<RefCell<LiquidGpu>>,
    pub visual: SpriteVisual,
    swap: IDXGISwapChain1,
    rtv: Option<ID3D11RenderTargetView>,
    size: (u32, u32),
}

const LENS_PAD: u32 = 2;

impl GpuLens {
    pub fn new(compositor: &Compositor, gpu: Rc<RefCell<LiquidGpu>>, w: u32, h: u32) -> Result<Self> {
        let (w, h) = (w.max(4) + LENS_PAD * 2, h.max(4) + LENS_PAD * 2);
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: w,
            Height: h,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Scaling: DXGI_SCALING_STRETCH,
            ..Default::default()
        };
        unsafe {
            let g = gpu.try_borrow().map_err(|_| Error::empty())?;
            let swap = g.factory.CreateSwapChainForComposition(&g.device, &desc, None)?;
            let back: ID3D11Texture2D = swap.GetBuffer(0)?;
            let mut rtv = None;
            g.device.CreateRenderTargetView(&back, None, Some(&mut rtv))?;
            let rtv = rtv.ok_or_else(Error::empty)?;
            let surface = compositor.cast::<ICompositorInterop>()?.CreateCompositionSurfaceForSwapChain(&swap)?;
            let brush = compositor.CreateSurfaceBrushWithSurface(&surface)?;
            brush.SetStretch(CompositionStretch::Fill)?;
            let visual = compositor.CreateSpriteVisual()?;
            visual.SetBrush(&brush)?;
            visual.SetIsVisible(true)?;
            drop(g);
            Ok(Self { gpu, visual, swap, rtv: Some(rtv), size: (w, h) })
        }
    }

    pub fn device_healthy(&self) -> bool {
        self.gpu.try_borrow().is_ok_and(|g| unsafe { g.device.GetDeviceRemovedReason().is_ok() })
    }

    pub fn render(&mut self, monitor_id: isize, overlay: (f32, f32), shape: Shape, params: &LiquidParams, scale: f32) -> Result<bool> {
        let rw = (shape.rect.w.round() as u32).clamp(4, 3840);
        let rh = (shape.rect.h.round() as u32).clamp(4, 2160);
        let sw = rw + LENS_PAD * 2;
        let sh = rh + LENS_PAD * 2;
        let g = self.gpu.try_borrow().map_err(|_| Error::empty())?;
        unsafe {
            g.device.GetDeviceRemovedReason()?;
        }
        let Some(srv) = g.backdrop_srv(monitor_id) else {
            return Ok(false);
        };
        unsafe {
            if self.size != (sw, sh) || self.rtv.is_none() {
                g.ctx.OMSetRenderTargets(None, None);
                self.rtv = None;
                self.size = (0, 0);
                self.swap.ResizeBuffers(0, sw, sh, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SWAP_CHAIN_FLAG(0))?;
                let back: ID3D11Texture2D = self.swap.GetBuffer(0)?;
                let mut rtv = None;
                g.device.CreateRenderTargetView(&back, None, Some(&mut rtv))?;
                self.rtv = Some(rtv.ok_or_else(Error::empty)?);
                self.size = (sw, sh);
            }

            let rect_w = shape.rect.w.max(4.0);
            let rect_h = shape.rect.h.max(4.0);
            let min_half = (rect_w * 0.5).min(rect_h * 0.5).max(1.0);
            let radius = shape.radius.min(min_half).max(1.0);
            let edge = (params.edge * scale).min(min_half).max(1.0);
            // Light from upper-left (-55 deg), matching macOS & Atrium glass specular rim.
            let lx = -0.55f32;
            let ly = -0.835f32;
            let inv_len = 1.0 / (lx * lx + ly * ly).sqrt();

            let cb = GlassCb {
                rect_pos: [shape.rect.x, shape.rect.y],
                rect_size: [rect_w, rect_h],
                overlay_size: [overlay.0.max(1.0), overlay.1.max(1.0)],
                radius,
                edge,
                refract: params.refraction_px(scale),
                dispersion: params.dispersion.clamp(0.0, 0.5),
                blur_lod: params.blur_lod.clamp(0.0, 6.0),
                blur_mix: params.blur_mix.clamp(0.0, 1.0),
                tint: [params.tint_rgb[0], params.tint_rgb[1], params.tint_rgb[2], params.tint_mix.clamp(0.0, 0.95)],
                highlight: params.highlight.clamp(0.0, 1.2),
                dark: if params.dark { 1.0 } else { 0.0 },
                light_dir: [lx * inv_len, ly * inv_len],
                optics: optics(rect_w, rect_h, scale),
            };

            let vp = D3D11_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: sw as f32, Height: sh as f32, MinDepth: 0.0, MaxDepth: 1.0 };
            g.ctx.UpdateSubresource(&g.glass_cb, 0, None, &cb as *const _ as *const c_void, 0, 0);
            g.ctx.RSSetViewports(Some(&[vp]));
            g.ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            g.ctx.IASetInputLayout(None);
            g.ctx.VSSetShader(&g.vs, None);
            g.ctx.PSSetShader(&g.glass_ps, None);
            g.ctx.PSSetSamplers(0, Some(&[Some(g.sampler.clone())]));
            g.ctx.PSSetConstantBuffers(0, Some(&[Some(g.glass_cb.clone())]));
            g.ctx.PSSetShaderResources(0, Some(&[Some(srv)]));
            g.ctx.OMSetBlendState(None, None, u32::MAX);
            g.ctx.OMSetRenderTargets(Some(std::slice::from_ref(&self.rtv)), None);
            g.ctx.Draw(3, 0);
            let empty_srv: [Option<ID3D11ShaderResourceView>; 1] = [None];
            g.ctx.PSSetShaderResources(0, Some(&empty_srv));
            g.ctx.OMSetRenderTargets(None, None);
            self.swap.Present(0, DXGI_PRESENT(0)).ok()?;
            Ok(true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutdown_releases_the_shared_device_before_thread_exit() {
        let gpu = LiquidGpu::shared().unwrap();
        let device = Rc::downgrade(&gpu);
        drop(gpu);
        assert_eq!(device.strong_count(), 1);
        LiquidGpu::shutdown();
        assert!(device.upgrade().is_none());
        LiquidGpu::shutdown();
    }

    #[test]
    fn frost_thresholds_and_specular_width_follow_dips() {
        assert_eq!(size_of::<GlassCb>() % 16, 0);
        for dpi in [1., 1.25, 1.5, 2., 3.] {
            for side in [48., 110., 175., 240., 350.] {
                let [short, scale, ..] = optics(side * dpi, 500. * dpi, dpi);
                assert_eq!(short, side);
                assert!((2.85 * dpi / scale - 2.85).abs() < 1e-5);
            }
        }
    }
    #[test]
    fn refraction_keeps_the_full_slider_range_at_high_dpi() {
        for scale in [1.0, 1.71, 2.0, 3.0] {
            let mut previous = 0.0;
            for step in 0..=60 {
                let glass = LiquidParams::from_look(true, false, 0.6478, step as f32, Color::BLACK);
                let px = glass.refraction_px(scale);
                if step as f32 * scale <= 64.0 {
                    assert_eq!(px, step as f32 * scale);
                }
                assert!(px < 96.0 && (step == 0 || px > previous));
                previous = px;
            }
        }
    }

    #[test]
    fn static_desktop_flushes_mips_on_bounds_expansion_only_once() {
        let bar = [0, 90, 100, 100];
        let panel = [20, 20, 80, 60];
        let mut pending = Unfiltered::default();
        let mut last = vec![bar];
        pending.record(&[panel]);
        assert!(!pending.expose(&[bar], &mut last));
        assert_eq!(last, [bar]);
        // No intervening AcquireNextFrame success.
        assert!(pending.expose(&[bar, panel], &mut last));
        assert_eq!(last, [panel]);
        assert!(!pending.expose(&[bar, panel], &mut last));
    }

    #[test]
    fn cursor_updates_and_zero_accumulated_frames_leave_the_texture_alone() {
        let mut info = DXGI_OUTDUPL_FRAME_INFO { LastMouseUpdateTime: 42, ..Default::default() };
        assert!(!desktop_changed(&info));
        info.LastPresentTime = 3;
        assert!(!desktop_changed(&info));
        info.AccumulatedFrames = 2;
        assert!(desktop_changed(&info));
        info.LastPresentTime = 0;
        assert!(!desktop_changed(&info));
    }

    #[test]
    fn unchanged_lenses_ignore_motion_in_the_gap_but_refresh_exposed_pixels() {
        let watch = [[10, 10, 40, 40], [0, 80, 100, 100]];
        let mut pending = Unfiltered::default();
        let mut last = vec![];
        for i in 0..500 {
            pending.record(&[[i, 52, i + 1, 74]])
        }
        assert!(pending.0.len() <= 64);
        assert!(!pending.expose(&watch, &mut last));
        assert!(pending.expose(&[[10, 10, 40, 53], watch[1]], &mut last));
        assert!(last.iter().any(|&r| intersection([10, 52, 12, 53], r).is_some()));
        assert_eq!(intersection([0, 0, 10, 20], watch[0]), None);
    }

    #[test]
    fn shaders_compile() {
        assert!(!compile_shader(VS_SRC, b"main\0", b"vs_5_0\0").unwrap().is_empty());
        assert!(!compile_shader(GLASS_PS_SRC, b"main\0", b"ps_5_0\0").unwrap().is_empty());
    }
}
