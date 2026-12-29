//! Reads .ico files. The build script uses it too.

/// Each image with its entry in the file's list, whose first byte is the width, or 0 for 256.
pub fn images(ico: &[u8]) -> impl Iterator<Item = (&[u8; 16], &[u8])> {
    let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
    let entries = ico[6..].as_chunks::<16>().0.iter().take(count);
    entries.map(|entry| {
        let [size, start] =
            [8, 12].map(|at| u32::from_le_bytes(entry[at..at + 4].try_into().unwrap()) as usize);
        (entry, &ico[start..start + size])
    })
}
