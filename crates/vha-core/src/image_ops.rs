//! Pure image operations on raw RGB buffers (image-ops.ts): resize,
//! affine warp, canvas padding and NCHW blob conversion. Extracted
//! verbatim from face_infer.rs; decode/encode (file IO) and the
//! inference engine stay there.

#[derive(Clone)]
pub struct RawImage {
  pub data: Vec<u8>, // RGB, row-major, width*height*3
  pub width: usize,
  pub height: usize,
}

fn reflect101(mut i: i64, n: usize) -> usize {
  if n == 1 {
    return 0;
  }
  let n = n as i64;
  while i < 0 || i >= n {
    if i < 0 {
      i = -i;
    }
    if i >= n {
      i = 2 * n - 2 - i;
    }
  }
  i as usize
}

/// Bilinear resize with cv2.resize INTER_LINEAR coordinate mapping.
pub fn resize_bilinear(src: &RawImage, new_width: usize, new_height: usize) -> RawImage {
  let (sw, sh) = (src.width, src.height);
  let mut out = vec![0u8; new_width * new_height * 3];
  let scale_x = sw as f64 / new_width as f64;
  let scale_y = sh as f64 / new_height as f64;
  for y in 0..new_height {
    let fy = (y as f64 + 0.5) * scale_y - 0.5;
    let y0 = fy.floor() as i64;
    let wy = fy - y0 as f64;
    let (ya, yb) = (reflect101(y0, sh), reflect101(y0 + 1, sh));
    for x in 0..new_width {
      let fx = (x as f64 + 0.5) * scale_x - 0.5;
      let x0 = fx.floor() as i64;
      let wx = fx - x0 as f64;
      let (xa, xb) = (reflect101(x0, sw), reflect101(x0 + 1, sw));
      let o = (y * new_width + x) * 3;
      let i00 = (ya * sw + xa) * 3;
      let i01 = (ya * sw + xb) * 3;
      let i10 = (yb * sw + xa) * 3;
      let i11 = (yb * sw + xb) * 3;
      for c in 0..3 {
        let v = src.data[i00 + c] as f64 * (1.0 - wx) * (1.0 - wy)
          + src.data[i01 + c] as f64 * wx * (1.0 - wy)
          + src.data[i10 + c] as f64 * (1.0 - wx) * wy
          + src.data[i11 + c] as f64 * wx * wy;
        out[o + c] = v.round() as u8;
      }
    }
  }
  RawImage {
    data: out,
    width: new_width,
    height: new_height,
  }
}

/// Affine warp with cv2.warpAffine semantics (M maps source ->
/// destination; bilinear sampling; out-of-source samples are 0).
pub fn warp_affine(src: &RawImage, m: [f64; 6], out_width: usize, out_height: usize) -> RawImage {
  let [a, b, tx, c, d, ty] = m;
  let det = a * d - b * c;
  assert!(det != 0.0, "singular affine matrix");
  let (ia, ib, ic, id) = (d / det, -b / det, -c / det, a / det);
  let itx = -(ia * tx + ib * ty);
  let ity = -(ic * tx + id * ty);
  let (sw, sh) = (src.width as i64, src.height as i64);
  let sample = |x: i64, y: i64, ch: usize| -> f64 {
    if x < 0 || y < 0 || x >= sw || y >= sh {
      0.0
    } else {
      src.data[((y * sw + x) * 3) as usize + ch] as f64
    }
  };
  let mut out = vec![0u8; out_width * out_height * 3];
  for y in 0..out_height {
    for x in 0..out_width {
      let sx = ia * x as f64 + ib * y as f64 + itx;
      let sy = ic * x as f64 + id * y as f64 + ity;
      let x0 = sx.floor() as i64;
      let y0 = sy.floor() as i64;
      let wx = sx - x0 as f64;
      let wy = sy - y0 as f64;
      let o = (y * out_width + x) * 3;
      for ch in 0..3 {
        let v = sample(x0, y0, ch) * (1.0 - wx) * (1.0 - wy)
          + sample(x0 + 1, y0, ch) * wx * (1.0 - wy)
          + sample(x0, y0 + 1, ch) * (1.0 - wx) * wy
          + sample(x0 + 1, y0 + 1, ch) * wx * wy;
        out[o + ch] = v.round() as u8;
      }
    }
  }
  RawImage {
    data: out,
    width: out_width,
    height: out_height,
  }
}

/// Place src at the top-left of a zero-filled canvas.
pub fn pad_to_canvas(src: &RawImage, width: usize, height: usize) -> RawImage {
  let mut out = vec![0u8; width * height * 3];
  for y in 0..src.height {
    let offset = y * width * 3;
    out[offset..offset + src.width * 3]
      .copy_from_slice(&src.data[y * src.width * 3..(y + 1) * src.width * 3]);
  }
  RawImage {
    data: out,
    width,
    height,
  }
}

/// NCHW float blob: (v - mean) / std per channel, RGB order preserved.
pub fn to_blob(img: &RawImage, mean: f32, std: f32) -> Vec<f32> {
  let n = img.width * img.height;
  let mut blob = vec![0.0f32; 3 * n];
  for i in 0..n {
    for c in 0..3 {
      blob[c * n + i] = (img.data[i * 3 + c] as f32 - mean) / std;
    }
  }
  blob
}

