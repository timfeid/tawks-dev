//! Native Linux FreeType glyph rasterizer using `FT_LOAD_TARGET_LIGHT` (vertical slight autohinting)
//! + 4x horizontal subpixel positioning — matching Chrome/Skia text crispness on Linux!

#[cfg(target_os = "linux")]
mod imp {
    use forma_core::FontFamily;
    use std::ffi::c_void;
    use std::os::raw::{c_char, c_int, c_long, c_uchar, c_uint};
    use std::ptr;

    #[repr(C)]
    struct FtVector {
        x: c_long,
        y: c_long,
    }

    #[repr(C)]
    struct FtBitmap {
        rows: c_uint,
        width: c_uint,
        pitch: c_int,
        buffer: *const c_uchar,
        num_grays: u16,
        pixel_mode: c_uchar,
        palette_mode: c_uchar,
        palette: *mut c_void,
    }

    #[link(name = "freetype")]
    unsafe extern "C" {
        fn FT_Init_FreeType(alibrary: *mut *mut c_void) -> c_int;
        fn FT_Done_FreeType(library: *mut c_void) -> c_int;
        fn FT_New_Memory_Face(
            library: *mut c_void,
            file_base: *const c_uchar,
            file_size: c_long,
            face_index: c_long,
            aface: *mut *mut c_void,
        ) -> c_int;
        fn FT_Done_Face(face: *mut c_void) -> c_int;
        fn FT_Set_Char_Size(
            face: *mut c_void,
            char_width: c_long,
            char_height: c_long,
            horz_res: c_uint,
            vert_res: c_uint,
        ) -> c_int;
        fn FT_Set_Var_Design_Coordinates(
            face: *mut c_void,
            num_coords: c_uint,
            coords: *const c_long,
        ) -> c_int;
        fn FT_Set_Transform(face: *mut c_void, matrix: *const c_void, delta: *const FtVector);
        fn FT_Load_Glyph(face: *mut c_void, glyph_index: c_uint, load_flags: c_int) -> c_int;
    }

    // Verified on x86_64 Linux libfreetype.so.6 (64-bit FT_Long = 8 bytes):
    const FACE_GLYPH_OFF: usize = 152;
    const SLOT_BITMAP_OFF: usize = 152;
    const SLOT_BITMAP_LEFT_OFF: usize = 192;
    const SLOT_BITMAP_TOP_OFF: usize = 196;

    const FT_LOAD_RENDER: c_int = 4;
    const FT_LOAD_TARGET_LIGHT: c_int = 65536;
    const FT_PIXEL_MODE_GRAY: c_uchar = 2;

    pub struct RasterizedGlyph {
        pub width: u32,
        pub height: u32,
        pub left: i32,
        pub top: i32,
        pub data: Vec<u8>,
    }

    struct FtFaceHandle {
        _owned_bytes: Box<[u8]>,
        face: *mut c_void,
    }

    pub struct FreeTypeRasterizer {
        lib: *mut c_void,
        sans_var: Option<FtFaceHandle>,
        brand_var: Option<FtFaceHandle>,
        mono_400: Option<FtFaceHandle>,
        mono_500: Option<FtFaceHandle>,
        mono_600: Option<FtFaceHandle>,
        mono_700: Option<FtFaceHandle>,
        fallbacks: Vec<FtFaceHandle>,
    }

    impl FreeTypeRasterizer {
        pub fn new(
            sans_bytes: Option<&[u8]>,
            brand_bytes: Option<&[u8]>,
            mono_400: Option<&[u8]>,
            mono_500: Option<&[u8]>,
            mono_600: Option<&[u8]>,
            mono_700: Option<&[u8]>,
            fallback_bytes: &[&[u8]],
        ) -> Option<Self> {
            let mut lib: *mut c_void = ptr::null_mut();
            let err = unsafe { FT_Init_FreeType(&mut lib) };
            if err != 0 || lib.is_null() {
                return None;
            }
            let load_mem = |bytes: Option<&[u8]>| -> Option<FtFaceHandle> {
                let raw = bytes?;
                let boxed: Box<[u8]> = raw.to_vec().into_boxed_slice();
                let mut face: *mut c_void = ptr::null_mut();
                let rc = unsafe {
                    FT_New_Memory_Face(
                        lib,
                        boxed.as_ptr(),
                        boxed.len() as c_long,
                        0,
                        &mut face,
                    )
                };
                if rc != 0 || face.is_null() {
                    return None;
                }
                Some(FtFaceHandle {
                    _owned_bytes: boxed,
                    face,
                })
            };
            let mut fallbacks = Vec::new();
            for fb in fallback_bytes {
                if let Some(h) = load_mem(Some(*fb)) {
                    fallbacks.push(h);
                }
            }
            Some(Self {
                lib,
                sans_var: load_mem(sans_bytes),
                brand_var: load_mem(brand_bytes),
                mono_400: load_mem(mono_400),
                mono_500: load_mem(mono_500),
                mono_600: load_mem(mono_600),
                mono_700: load_mem(mono_700),
                fallbacks,
            })
        }

        fn face_for(&self, family: FontFamily, qweight: u16, fallback_idx: u8) -> *mut c_void {
            if fallback_idx > 0 {
                return self
                    .fallbacks
                    .get((fallback_idx - 1) as usize)
                    .map(|h| h.face)
                    .unwrap_or(ptr::null_mut());
            }
            let handle = match family {
                FontFamily::Mono => match qweight {
                    0..=450 => self.mono_400.as_ref(),
                    451..=550 => self.mono_500.as_ref().or(self.mono_400.as_ref()),
                    551..=650 => self.mono_600.as_ref().or(self.mono_700.as_ref()),
                    _ => self.mono_700.as_ref().or(self.mono_600.as_ref()),
                }
                .or(self.sans_var.as_ref()),
                FontFamily::Brand => self.brand_var.as_ref().or(self.sans_var.as_ref()),
                FontFamily::Sans => self.sans_var.as_ref(),
            };
            handle.map(|h| h.face).unwrap_or(ptr::null_mut())
        }

        pub fn rasterize(
            &mut self,
            glyph_id: u16,
            family: FontFamily,
            qweight: u16,
            fallback_idx: u8,
            size_px: f32,
            subpx_q: u8,
        ) -> Option<RasterizedGlyph> {
            let face = self.face_for(family, qweight, fallback_idx);
            if face.is_null() {
                return None;
            }
            unsafe {
                let sz_26_6 = (size_px * 64.0).round().max(64.0) as c_long;
                if FT_Set_Char_Size(face, 0, sz_26_6, 72, 72) != 0 {
                    return None;
                }
                if fallback_idx == 0 {
                    match family {
                        FontFamily::Sans => {
                            // NotoSans-Variable.ttf axis order: [0] wght, [1] wdth
                            let coords = [
                                (qweight as c_long) << 16,
                                100i64 << 16,
                            ];
                            let _ = FT_Set_Var_Design_Coordinates(face, 2, coords.as_ptr());
                        }
                        FontFamily::Brand => {
                            // Inter-Variable.ttf axis order: [0] opsz, [1] wght
                            let opsz_16_16 = (size_px.clamp(14.0, 32.0) * 65536.0).round() as c_long;
                            let coords = [opsz_16_16, (qweight as c_long) << 16];
                            let _ = FT_Set_Var_Design_Coordinates(face, 2, coords.as_ptr());
                        }
                        FontFamily::Mono => {}
                    }
                }
                let delta = FtVector {
                    x: ((subpx_q & 3) as c_long) * 16,
                    y: 0,
                };
                FT_Set_Transform(face, ptr::null(), &delta);

                let flags = FT_LOAD_RENDER | FT_LOAD_TARGET_LIGHT;
                if FT_Load_Glyph(face, glyph_id as c_uint, flags) != 0 {
                    return None;
                }
                let slot_ptr = *(face.cast::<u8>().add(FACE_GLYPH_OFF).cast::<*const u8>());
                if slot_ptr.is_null() {
                    return None;
                }
                let bmp = &*(slot_ptr.add(SLOT_BITMAP_OFF).cast::<FtBitmap>());
                let left = *(slot_ptr.add(SLOT_BITMAP_LEFT_OFF).cast::<c_int>());
                let top = *(slot_ptr.add(SLOT_BITMAP_TOP_OFF).cast::<c_int>());
                if bmp.width == 0 || bmp.rows == 0 || bmp.buffer.is_null() {
                    return None;
                }
                if bmp.pixel_mode != FT_PIXEL_MODE_GRAY {
                    return None;
                }
                let w = bmp.width;
                let h = bmp.rows;
                let pitch = bmp.pitch;
                let mut data = vec![0u8; (w * h) as usize];
                for y in 0..h {
                    let src_row = if pitch >= 0 {
                        bmp.buffer.add((y as usize) * (pitch as usize))
                    } else {
                        bmp.buffer.add(((h - 1 - y) as usize) * ((-pitch) as usize))
                    };
                    let dst_off = (y * w) as usize;
                    ptr::copy_nonoverlapping(src_row, data.as_mut_ptr().add(dst_off), w as usize);
                }
                let _ = c_char::default();
                Some(RasterizedGlyph {
                    width: w,
                    height: h,
                    left,
                    top,
                    data,
                })
            }
        }
    }

    impl Drop for FreeTypeRasterizer {
        fn drop(&mut self) {
            unsafe {
                for h in self.fallbacks.drain(..) {
                    if !h.face.is_null() {
                        FT_Done_Face(h.face);
                    }
                }
                for opt in [
                    &mut self.sans_var,
                    &mut self.brand_var,
                    &mut self.mono_400,
                    &mut self.mono_500,
                    &mut self.mono_600,
                    &mut self.mono_700,
                ] {
                    if let Some(h) = opt.take() {
                        if !h.face.is_null() {
                            FT_Done_Face(h.face);
                        }
                    }
                }
                if !self.lib.is_null() {
                    FT_Done_FreeType(self.lib);
                }
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use forma_core::FontFamily;

    pub struct RasterizedGlyph {
        pub width: u32,
        pub height: u32,
        pub left: i32,
        pub top: i32,
        pub data: Vec<u8>,
    }

    pub struct FreeTypeRasterizer;

    impl FreeTypeRasterizer {
        pub fn new(
            _sans_bytes: Option<&[u8]>,
            _brand_bytes: Option<&[u8]>,
            _mono_400: Option<&[u8]>,
            _mono_500: Option<&[u8]>,
            _mono_600: Option<&[u8]>,
            _mono_700: Option<&[u8]>,
            _fallback_bytes: &[&[u8]],
        ) -> Option<Self> {
            None
        }

        pub fn rasterize(
            &mut self,
            _glyph_id: u16,
            _family: FontFamily,
            _qweight: u16,
            _fallback_idx: u8,
            _size_px: f32,
            _subpx_q: u8,
        ) -> Option<RasterizedGlyph> {
            None
        }
    }
}

pub use imp::FreeTypeRasterizer;
