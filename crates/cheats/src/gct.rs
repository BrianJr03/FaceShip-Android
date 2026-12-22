//! GCT files: the compiled code list the console's code loaders read. An 8-byte header
//! (`00D0C0DE 00D0C0DE`), then lines of two big-endian u32s, up to `F0000000 00000000`. A GCT
//! has no names: its lines are one code list.

const HEADER: [u8; 8] = [0x00, 0xD0, 0xC0, 0xDE, 0x00, 0xD0, 0xC0, 0xDE];
const END: (u32, u32) = (0xF000_0000, 0);

/// Why bytes are not a GCT file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GctError {
    /// It does not start with the GCT header.
    NoHeader,
    /// Its lines stop partway through one (with no end line before that).
    BadLength,
}

impl std::fmt::Display for GctError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GctError::NoHeader => f.write_str("it does not start with the GCT header"),
            GctError::BadLength => f.write_str("its last line is cut short"),
        }
    }
}

pub fn is_gct(bytes: &[u8]) -> bool {
    bytes.starts_with(&HEADER)
}

/// The lines of a GCT file, up to its end line (left out). The end line may be missing; what
/// follows it, padding of any length, is ignored.
pub fn parse_gct(bytes: &[u8]) -> Result<Vec<(u32, u32)>, GctError> {
    let body = bytes.strip_prefix(&HEADER[..]).ok_or(GctError::NoHeader)?;
    let (chunks, rest) = body.as_chunks::<8>();
    let mut lines = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        let line = (u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]), u32::from_be_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]));
        if line == END {
            return Ok(lines);
        }
        lines.push(line);
    }
    if rest.is_empty() { Ok(lines) } else { Err(GctError::BadLength) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gct(lines: &[(u32, u32)]) -> Vec<u8> {
        let mut out = HEADER.to_vec();
        for (a, b) in lines {
            out.extend_from_slice(&a.to_be_bytes());
            out.extend_from_slice(&b.to_be_bytes());
        }
        out
    }

    #[test]
    fn well_formed() {
        let bytes = gct(&[(0x0400_1000, 0x63), (0x2000_1004, 1), (0xE200_0001, 0), END]);
        assert!(is_gct(&bytes));
        assert_eq!(parse_gct(&bytes), Ok(vec![(0x0400_1000, 0x63), (0x2000_1004, 1), (0xE200_0001, 0)]));
    }

    #[test]
    fn no_end_line() {
        assert_eq!(parse_gct(&gct(&[(0x0400_1000, 0x63)])), Ok(vec![(0x0400_1000, 0x63)]));
    }

    #[test]
    fn padding_after_the_end_is_ignored() {
        let mut bytes = gct(&[(0x0400_1000, 0x63), END, (0x0400_2000, 1)]);
        bytes.extend_from_slice(&[0; 5]);
        assert_eq!(parse_gct(&bytes), Ok(vec![(0x0400_1000, 0x63)]));
    }

    #[test]
    fn wrong_header() {
        let mut bytes = gct(&[(0x0400_1000, 0x63), END]);
        bytes[7] = 0xDF;
        assert!(!is_gct(&bytes));
        assert_eq!(parse_gct(&bytes), Err(GctError::NoHeader));
        assert_eq!(parse_gct(b"[Gecko]\n$Lives\n"), Err(GctError::NoHeader));
        assert_eq!(parse_gct(&HEADER[..4]), Err(GctError::NoHeader));
    }

    #[test]
    fn line_cut_short() {
        let mut bytes = gct(&[(0x0400_1000, 0x63)]);
        bytes.extend_from_slice(&[0xF0, 0, 0]);
        assert_eq!(parse_gct(&bytes), Err(GctError::BadLength));
    }

    #[test]
    fn empty_body() {
        assert_eq!(parse_gct(&HEADER), Ok(vec![]));
        assert_eq!(parse_gct(&gct(&[END])), Ok(vec![]));
    }
}
