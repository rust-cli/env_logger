use std::{io, sync::Mutex};

use crate::writer::WriteStyle;

#[derive(Debug)]
pub(crate) struct BufferWriter {
    target: WritableTarget,
    write_style: WriteStyle,
}

impl BufferWriter {
    pub(crate) fn stderr(is_test: bool, write_style: WriteStyle) -> Self {
        Self {
            target: if is_test {
                WritableTarget::PrintStderr
            } else {
                WritableTarget::WriteStderr
            },
            write_style,
        }
    }

    pub(crate) fn stdout(is_test: bool, write_style: WriteStyle) -> Self {
        Self {
            target: if is_test {
                WritableTarget::PrintStdout
            } else {
                WritableTarget::WriteStdout
            },
            write_style,
        }
    }

    pub(crate) fn pipe(
        pipe: Box<Mutex<dyn io::Write + Send + 'static>>,
        write_style: WriteStyle,
    ) -> Self {
        Self {
            target: WritableTarget::Pipe(pipe),
            write_style,
        }
    }

    pub(crate) fn write_style(&self) -> WriteStyle {
        self.write_style
    }

    pub(crate) fn buffer(&self) -> Buffer {
        Buffer(Vec::new())
    }

    pub(crate) fn print(&self, buf: &Buffer) -> io::Result<()> {
        #![allow(clippy::print_stdout, reason = "enabled for tests only")]
        #![allow(clippy::print_stderr, reason = "enabled for tests only")]

        use std::io::Write as _;

        #[cfg(not(feature = "color"))]
        let buf = escape_control_bytes(buf.as_bytes());
        #[cfg(not(feature = "color"))]
        let buf = buf.as_slice();
        #[cfg(feature = "color")]
        let buf = buf.as_bytes();
        match &self.target {
            WritableTarget::WriteStdout => {
                let stream = io::stdout();
                #[cfg(feature = "color")]
                let stream = anstream::AutoStream::new(stream, self.write_style.into());
                let mut stream = stream.lock();
                stream.write_all(buf)?;
                stream.flush()?;
            }
            WritableTarget::PrintStdout => {
                #[cfg(feature = "color")]
                let buf = adapt(buf, self.write_style)?;
                #[cfg(feature = "color")]
                let buf = &buf;
                let buf = String::from_utf8_lossy(buf);
                print!("{buf}");
            }
            WritableTarget::WriteStderr => {
                let stream = io::stderr();
                #[cfg(feature = "color")]
                let stream = anstream::AutoStream::new(stream, self.write_style.into());
                let mut stream = stream.lock();
                stream.write_all(buf)?;
                stream.flush()?;
            }
            WritableTarget::PrintStderr => {
                #[cfg(feature = "color")]
                let buf = adapt(buf, self.write_style)?;
                #[cfg(feature = "color")]
                let buf = &buf;
                let buf = String::from_utf8_lossy(buf);
                eprint!("{buf}");
            }
            WritableTarget::Pipe(pipe) => {
                #[cfg(feature = "color")]
                let buf = adapt(buf, self.write_style)?;
                #[cfg(feature = "color")]
                let buf = &buf;
                let mut stream = pipe.lock().expect("no panics while held");
                stream.write_all(buf)?;
                stream.flush()?;
            }
        }

        Ok(())
    }
}

#[cfg(feature = "color")]
fn adapt(buf: &[u8], write_style: WriteStyle) -> io::Result<Vec<u8>> {
    use std::io::Write as _;

    let adapted = Vec::with_capacity(buf.len());
    let mut stream = anstream::AutoStream::new(adapted, write_style.into());
    stream.write_all(buf)?;
    let adapted = stream.into_inner();
    Ok(adapted)
}

#[cfg(not(feature = "color"))]
fn escape_control_bytes(buf: &[u8]) -> Vec<u8> {
    const HEX: &[u8; 16] = b"0123456789abcdef";

    let mut escaped = Vec::with_capacity(buf.len());
    for &byte in buf {
        match byte {
            b'\n' | b'\t' => escaped.push(byte),
            0x00..=0x1f | 0x7f => escaped.extend_from_slice(&[
                0x5c, // backslash
                b'x',
                HEX[(byte >> 4) as usize],
                HEX[(byte & 0x0f) as usize],
            ]),
            _ => escaped.push(byte),
        }
    }
    escaped
}

#[cfg(all(test, not(feature = "color")))]
mod tests {
    use super::escape_control_bytes;

    #[test]
    fn escapes_ansi_escapes_but_keeps_newline_and_tab() {
        let mut expected = br"red\x1b[31mtext".to_vec();
        expected.extend_from_slice(b"\nnext\tcell");

        assert_eq!(
            escape_control_bytes(b"red\x1b[31mtext\nnext\tcell"),
            expected
        );
    }

    #[test]
    fn escapes_other_control_bytes_and_del() {
        assert_eq!(
            escape_control_bytes(b"a\rb\x00c\x7fd"),
            br"a\x0db\x00c\x7fd"
        );
    }

    #[test]
    fn leaves_printable_text_alone() {
        assert_eq!(escape_control_bytes("héllo".as_bytes()), "héllo".as_bytes());
    }
}

pub(crate) struct Buffer(Vec<u8>);

impl Buffer {
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    pub(crate) fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.extend(buf);
        Ok(buf.len())
    }

    pub(crate) fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl std::fmt::Debug for Buffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        String::from_utf8_lossy(self.as_bytes()).fmt(f)
    }
}

/// Log target, either `stdout`, `stderr` or a custom pipe.
///
/// Same as `Target`, except the pipe is wrapped in a mutex for interior mutability.
pub(crate) enum WritableTarget {
    /// Logs will be written to standard output.
    WriteStdout,
    /// Logs will be printed to standard output.
    PrintStdout,
    /// Logs will be written to standard error.
    WriteStderr,
    /// Logs will be printed to standard error.
    PrintStderr,
    /// Logs will be sent to a custom pipe.
    Pipe(Box<Mutex<dyn io::Write + Send + 'static>>),
}

impl std::fmt::Debug for WritableTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            match self {
                Self::WriteStdout => "stdout",
                Self::PrintStdout => "stdout",
                Self::WriteStderr => "stderr",
                Self::PrintStderr => "stderr",
                Self::Pipe(_) => "pipe",
            }
        )
    }
}
