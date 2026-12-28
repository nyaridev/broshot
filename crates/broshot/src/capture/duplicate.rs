//! Duplicate: a screen's picture straight from the graphics card (Desktop Duplication): for one in HDR, whose colors
//! Windows' ordinary copy gets wrong, and for a game that has the screen to itself, which is black there. An HDR picture
//! is brought to the ordinary range: what's as bright as a white page or darker keeps its exact color, brighter light is
//! drawn as white.

// ── Imports ───────────────────────────────
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use broshot_core::Picture;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_FLAG, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_FLAG, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_RESOURCE_MISC_FLAG, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, D3D11CreateDevice,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_MODE_ROTATION, DXGI_MODE_ROTATION_ROTATE90,
    DXGI_MODE_ROTATION_ROTATE180, DXGI_MODE_ROTATION_ROTATE270,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO, IDXGIAdapter1, IDXGIFactory1, IDXGIOutput5,
    IDXGIOutputDuplication,
};
use windows::core::{Interface, Result};

// ── Constants ─────────────────────────────
/// How long the first picture may take. It's there at once, or with the next change on the screen.
const PATIENCE: Duration = Duration::from_millis(300);

// ── Colors ────────────────────────────────
/// A number of 16 bits as the graphics card writes them.
fn half(bits: u16) -> f32 {
    let (sign, exponent, rest) = (bits >> 15, i32::from(bits >> 10 & 31), f32::from(bits & 1023));
    let value = match exponent {
        0 => rest * 2.0_f32.powi(-24),
        31 => f32::MAX,
        _ => (1.0 + rest / 1024.0) * 2.0_f32.powi(exponent - 15),
    };
    if sign == 1 { -value } else { value }
}

/// Every number of 16 bits, read once.
static HALVES: LazyLock<Vec<f32>> = LazyLock::new(|| (0..=u16::MAX).map(half).collect());

/// A share of white light as a screen's byte (sRGB).
fn encoded(light: f32) -> u8 {
    static STEPS: LazyLock<Vec<u8>> = LazyLock::new(|| {
        let byte = |step: u32| {
            let light = step as f32 / 65535.0;
            let curved = if light <= 0.003_130_8 { light * 12.92 } else { 1.055 * light.powf(1.0 / 2.4) - 0.055 };
            (curved * 255.0).round() as u8
        };
        (0..=65535).map(byte).collect()
    });
    STEPS[(light.clamp(0.0, 1.0) * 65535.0).round() as usize]
}

/// A pixel of an HDR screen whose white is `white`, in the order Windows draws them.
fn plain(light: [f32; 3], white: f32) -> [u8; 4] {
    let mut light = light.map(|channel| channel / white);
    let brightest = light[0].max(light[1]).max(light[2]);
    if brightest > 1.0 {
        // Its own color as bright as it gets, and the more white the brighter it was.
        let whiter = 1.0 - 1.0 / brightest;
        light = light.map(|channel| (channel / brightest).max(0.0) * (1.0 - whiter) + whiter);
    }
    let [r, g, b] = light.map(encoded);
    [b, g, r, 255]
}

// ── The graphics card ─────────────────────
/// The part of the graphics card that drives the screen Windows names `name`.
fn output(name: &str) -> Result<Option<(IDXGIAdapter1, IDXGIOutput5)>> {
    // SAFETY: each interface keeps itself alive; asking past the last one is an error, which ends the search.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        for adapter in (0..).map_while(|at| factory.EnumAdapters1(at).ok()) {
            for output in (0..).map_while(|at| adapter.EnumOutputs(at).ok()) {
                let own = output.GetDesc()?.DeviceName;
                let end = own.iter().position(|c| *c == 0).unwrap_or(own.len());
                if String::from_utf16_lossy(&own[..end]) == name {
                    return Ok(Some((adapter, output.cast()?)));
                }
            }
        }
    }
    Ok(None)
}

/// The screen's first whole picture. Now and then it's an empty one, until something on the screen changes.
fn first(screen: &IDXGIOutputDuplication, read: impl Fn(&ID3D11Texture2D) -> Result<Picture>) -> Result<Picture> {
    let start = Instant::now();
    loop {
        let (mut about, mut frame) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
        // SAFETY: both are locals that outlive the call, and the frame is let go of before the next is asked for.
        let got = unsafe { screen.AcquireNextFrame(50, &mut about, &mut frame) };
        let over = start.elapsed() > PATIENCE;
        match got {
            Ok(()) => {
                let picture = frame.expect("a frame that was got").cast().and_then(|texture| read(&texture));
                // SAFETY: the frame acquired above.
                unsafe { screen.ReleaseFrame()? };
                let picture = picture?;
                let empty = || picture.rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[..3] == [0; 3]);
                if over || about.LastPresentTime != 0 || !empty() {
                    return Ok(picture);
                }
            }
            Err(error) if error.code() == DXGI_ERROR_WAIT_TIMEOUT && !over => {}
            Err(error) => return Err(error),
        }
    }
}

/// The rows of `picture` turned as the screen stands.
fn turned(picture: Picture, rotation: DXGI_MODE_ROTATION) -> Picture {
    let (w, h) = (picture.width, picture.height);
    let from: fn(u32, u32, u32, u32) -> (u32, u32) = match rotation {
        DXGI_MODE_ROTATION_ROTATE90 => |x, y, _, h| (y, h - 1 - x),
        DXGI_MODE_ROTATION_ROTATE180 => |x, y, w, h| (w - 1 - x, h - 1 - y),
        DXGI_MODE_ROTATION_ROTATE270 => |x, y, w, _| (w - 1 - y, x),
        _ => return picture,
    };
    let (width, height) = if rotation == DXGI_MODE_ROTATION_ROTATE180 { (w, h) } else { (h, w) };
    let pixels = (0..height).flat_map(|y| (0..width).map(move |x| from(x, y, w, h)));
    let rgba = pixels.flat_map(|(x, y)| picture.pixel(x, y)).collect();
    Picture::new(width, height, rgba)
}

fn duplicate(name: &str, white: Option<f32>) -> Result<Option<Picture>> {
    let Some((adapter, output)) = output(name)? else { return Ok(None) };
    // SAFETY: every pointer is to a local that outlives its call. The mapped pixels have the texture's height times
    // `RowPitch` bytes, and each row read is no longer than that.
    unsafe {
        let (mut device, mut context) = (None, None);
        D3D11CreateDevice(
            &adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_FLAG(0),
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
        let (device, context) = (device.expect("made above"), context.expect("made above"));
        let format = if white.is_some() { DXGI_FORMAT_R16G16B16A16_FLOAT } else { DXGI_FORMAT_B8G8R8A8_UNORM };
        let screen = output.DuplicateOutput1(&device, 0, &[format])?;
        let picture = first(&screen, |texture| {
            let mut about = D3D11_TEXTURE2D_DESC::default();
            texture.GetDesc(&mut about);
            about.Usage = D3D11_USAGE_STAGING;
            about.BindFlags = D3D11_BIND_FLAG(0).0 as u32;
            about.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            about.MiscFlags = D3D11_RESOURCE_MISC_FLAG(0).0 as u32;
            let mut own = None;
            device.CreateTexture2D(&about, None, Some(&mut own))?;
            let own = own.expect("made above");
            context.CopyResource(&own, texture);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            context.Map(&own, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let (wide, pitch) = (about.Width as usize, mapped.RowPitch as usize);
            let deep = about.Format == DXGI_FORMAT_R16G16B16A16_FLOAT;
            let mut rgba = Vec::with_capacity(wide * about.Height as usize * 4);
            for y in 0..about.Height as usize {
                let row = mapped.pData.cast::<u8>().add(y * pitch);
                if deep {
                    let row = std::slice::from_raw_parts(row.cast::<u16>(), wide * 4);
                    let white = white.unwrap_or(1.0);
                    let light = |bits: u16| HALVES[usize::from(bits)];
                    let pixels =
                        row.as_chunks::<4>().0.iter().map(|p| plain([light(p[0]), light(p[1]), light(p[2])], white));
                    rgba.extend(pixels.flatten());
                } else {
                    rgba.extend_from_slice(std::slice::from_raw_parts(row, wide * 4));
                }
            }
            context.Unmap(&own, 0);
            Ok(Picture::new(about.Width, about.Height, rgba))
        })?;
        let rotation = screen.GetDesc().Rotation;
        Ok(Some(turned(picture, rotation)))
    }
}

// ── Public API ────────────────────────────
/// The picture of the screen Windows names `name`, blue, green, red; `white` is how bright an HDR screen's white is.
pub fn take(name: &str, white: Option<f32>) -> std::result::Result<Picture, String> {
    match duplicate(name, white) {
        Ok(Some(picture)) => Ok(picture),
        Ok(None) => Err("no graphics card has this screen".into()),
        Err(error) => Err(error.message()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_16_bits_are_read_right() {
        for (bits, value) in [(0x0000, 0.0), (0x3c00, 1.0), (0xc000, -2.0), (0x3800, 0.5), (0x7bff, 65504.0)] {
            assert_eq!(half(bits), value);
        }
        assert!((half(0x0001) - 5.960_464_5e-8).abs() < 1e-12);
    }

    #[test]
    fn ordinary_colors_stay_exact_and_bright_light_turns_white() {
        // An ordinary byte as an HDR screen whose white is 2.5 shows it.
        let white = 2.5;
        for byte in 0..=255_u8 {
            let share = f32::from(byte) / 255.0;
            let light = if share <= 0.040_45 { share / 12.92 } else { ((share + 0.055) / 1.055).powf(2.4) };
            assert_eq!(plain([light * white, 0.0, light * white], white), [byte, 0, byte, 255]);
        }
        assert_eq!(plain([2.5, 2.5, 2.5], white), [255; 4]);
        let [b, g, r, _] = plain([25.0, 2.5, 2.5], white);
        assert_eq!((r, g, b), (255, g, g));
        assert!(g > 230, "a very bright red is nearly white, not a flat red");
        assert_eq!(plain([-0.5, 0.0, 0.0], white), [0, 0, 0, 255], "a color outside the ordinary range");
    }

    #[test]
    fn a_turned_screen_is_upright() {
        // One row of two pixels, as a screen turned a quarter gives it.
        let (a, b) = ([1, 1, 1, 255], [2, 2, 2, 255]);
        let row = || Picture::new(2, 1, [a, b].concat());
        let pixels = |rotation| {
            let picture = turned(row(), rotation);
            (picture.width, picture.height, picture.pixel(0, 0))
        };
        assert_eq!(pixels(DXGI_MODE_ROTATION_ROTATE90), (1, 2, a));
        assert_eq!(pixels(DXGI_MODE_ROTATION_ROTATE270), (1, 2, b));
        assert_eq!(pixels(DXGI_MODE_ROTATION_ROTATE180), (2, 1, b));
        assert_eq!(pixels(DXGI_MODE_ROTATION(1)), (2, 1, a));
    }
}
