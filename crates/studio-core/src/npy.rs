//! Minimal writer for NumPy `.npy` files (format version 1.0), loadable with
//! `numpy.load` and `torch.from_numpy(numpy.load(...))`. Little-endian, C order.

use std::io::{self, Write};

/// Element types supported by the writer.
pub trait NpyElement: Copy {
    /// NumPy dtype descriptor.
    const DESCR: &'static str;
    /// Little-endian bytes.
    fn write_le(self, out: &mut Vec<u8>);
}

impl NpyElement for f64 {
    const DESCR: &'static str = "<f8";
    fn write_le(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}

impl NpyElement for u32 {
    const DESCR: &'static str = "<u4";
    fn write_le(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}

impl NpyElement for u64 {
    const DESCR: &'static str = "<u8";
    fn write_le(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}

/// Serialize an array of the given shape.
pub fn to_npy<T: NpyElement>(shape: &[usize], data: &[T]) -> io::Result<Vec<u8>> {
    let expected: usize = shape.iter().product();
    if expected != data.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "shape {shape:?} needs {expected} elements, got {}",
                data.len()
            ),
        ));
    }
    let dims = match shape {
        [n] => format!("({n},)"),
        _ => format!(
            "({})",
            shape
                .iter()
                .map(|d| d.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    let mut header = format!(
        "{{'descr': '{}', 'fortran_order': False, 'shape': {dims}, }}",
        T::DESCR
    );
    // Magic (6) + version (2) + header length (2) + header must be a multiple of 64.
    let unpadded = 10 + header.len() + 1;
    header.push_str(&" ".repeat((64 - unpadded % 64) % 64));
    header.push('\n');
    let mut out = Vec::with_capacity(10 + header.len() + data.len() * 8);
    out.extend_from_slice(b"\x93NUMPY\x01\x00");
    out.extend_from_slice(&(header.len() as u16).to_le_bytes());
    out.extend_from_slice(header.as_bytes());
    for &v in data {
        v.write_le(&mut out);
    }
    Ok(out)
}

/// Write an array to `w`.
pub fn write_npy<T: NpyElement, W: Write>(mut w: W, shape: &[usize], data: &[T]) -> io::Result<()> {
    w.write_all(&to_npy(shape, data)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_layout() {
        let bytes = to_npy(&[2, 3], &[1.0f64, 2.0, 3.0, 4.0, 5.0, f64::NAN]).unwrap();
        assert_eq!(&bytes[..8], b"\x93NUMPY\x01\x00");
        let hlen = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
        assert_eq!((10 + hlen) % 64, 0);
        let header = std::str::from_utf8(&bytes[10..10 + hlen]).unwrap();
        assert!(header.starts_with("{'descr': '<f8', 'fortran_order': False, 'shape': (2, 3), }"));
        assert!(header.ends_with('\n'));
        let body = &bytes[10 + hlen..];
        assert_eq!(body.len(), 6 * 8);
        assert_eq!(f64::from_le_bytes(body[8..16].try_into().unwrap()), 2.0);
        assert!(f64::from_le_bytes(body[40..48].try_into().unwrap()).is_nan());
        assert!(to_npy(&[4], &[1u32, 2, 3]).is_err());
        let one_d = to_npy(&[3], &[1u32, 2, 3]).unwrap();
        assert!(std::str::from_utf8(&one_d[10..])
            .unwrap()
            .contains("'shape': (3,)"));
    }
}
