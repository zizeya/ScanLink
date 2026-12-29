use std::{mem::size_of, ptr::null_mut};
use windows_sys::Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*};

// Keep the captured bitmap in RAM and release every GDI handle before decoding.
pub fn capture() -> Result<String, String> {
    let (width, height, frame) = unsafe {
        let (x, y) = (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
        );
        let (w, h) = (
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        );
        if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > 64_000_000 {
            return Err("无法读取当前显示器尺寸".into());
        }
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return Err("无法访问桌面".into());
        }
        let dc = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let bmp = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut frame = None;
        if !dc.is_null() && !bmp.is_null() && !bits.is_null() {
            let prev = SelectObject(dc, bmp);
            if !prev.is_null() {
                if BitBlt(dc, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT) != 0
                    && GdiFlush() != 0
                {
                    let raw = std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize);
                    let (pixels, _) = raw.as_chunks::<4>();
                    frame = Some(
                        pixels
                            .iter()
                            .map(|p| {
                                ((p[2] as u32 * 77 + p[1] as u32 * 150 + p[0] as u32 * 29) >> 8)
                                    as u8
                            })
                            .collect::<Vec<u8>>(),
                    );
                }
                SelectObject(dc, prev);
            }
        }
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !dc.is_null() {
            DeleteDC(dc);
        }
        ReleaseDC(null_mut(), screen);
        (
            w as usize,
            h as usize,
            frame.ok_or("截图失败，请检查屏幕是否可见")?,
        )
    };
    decode(width, height, &frame)
}

fn decode(w: usize, h: usize, frame: &[u8]) -> Result<String, String> {
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| frame[y * w + x]);
    for grid in prepared.detect_grids() {
        if let Ok((_, s)) = grid.decode() {
            return Ok(s);
        }
    }
    Err("屏幕上未发现二维码，请放大后重试".into())
}
#[test]
fn blank_frame() {
    assert!(decode(400, 300, &vec![255; 120000]).is_err())
}

#[test]
fn known_qr() {
    let rows = [
        "111111100100101111111",
        "100000101001001000001",
        "101110100100001011101",
        "101110101001001011101",
        "101110100011101011101",
        "100000101110101000001",
        "111111101010101111111",
        "000000000011100000000",
        "111110111100110101010",
        "100111000110111110110",
        "101010110101010100010",
        "101000001010000100110",
        "101001111011011000000",
        "000000001100100001010",
        "111111101000101001110",
        "100000100100000011100",
        "101110101101111101111",
        "101110101101000001100",
        "101110101100100000100",
        "100000101110000001100",
        "111111101100111000110",
    ];
    let mut image = vec![255; 84100];
    for (y, row) in rows.iter().enumerate() {
        for (x, p) in row.bytes().enumerate() {
            if p == b'1' {
                for j in 0..10 {
                    let start = ((y + 4) * 10 + j) * 290 + (x + 4) * 10;
                    image[start..start + 10].fill(0);
                }
            }
        }
    }
    assert_eq!(decode(290, 290, &image).unwrap(), "QR-TEST-2026");
}
