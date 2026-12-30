use std::io::{self, BufRead, Read};

/// Longer than any sensible line.
const LONGEST_LINE: u64 = 64 * 1024;

/// The next line of a command that says something. `None` at the end of its output.
pub fn next_line(output: &mut impl BufRead) -> io::Result<Option<String>> {
    loop {
        let mut line = Vec::new();
        let length = (&mut *output)
            .take(LONGEST_LINE)
            .read_until(b'\n', &mut line)?;
        if length as u64 == LONGEST_LINE {
            return Err(io::Error::other("its line is too long"));
        }
        if length == 0 {
            return Ok(None);
        }
        let line = String::from_utf8_lossy(&line);
        if !line.trim().is_empty() {
            return Ok(Some(line.into_owned()));
        }
    }
}
