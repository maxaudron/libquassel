use std::io::Cursor;

use bytes::{Buf, BufMut, BytesMut};

use thiserror::Error;
use tokio::io::{AsyncRead, AsyncWrite};

use tokio_util::codec::{Decoder, Encoder, Framed, FramedRead, FramedWrite};

use flate2::Compress;
use flate2::Compression;
use flate2::Decompress;
use flate2::FlushCompress;
use flate2::FlushDecompress;

#[cfg(test)]
mod tests;

/// Builder for the QuasselCodec
#[derive(Default, Debug, Clone, Copy)]
pub struct Builder {
    /// Enable or Disable Compression
    compression: bool,
    /// The level of Compression
    compression_level: Compression,

    /// Maximum length of the frame
    max_frame_len: usize,
}

// An error when the number of bytes read is more than max frame length.
#[derive(Debug, Error)]
pub enum QuasselCodecError {
    #[error("field exceeded the maximum length allowed for a frame: {0}")]
    ExeededMaxFrameLength(u64),
    #[error("frame had invalid length")]
    InvalidFrameLength,
    #[error("no data decoded")]
    NoDataDecoded,

    #[error("failed to decompress data: {0}")]
    FlateDecompressError(#[from] flate2::DecompressError),
    #[error("failed to decompress data: {0}")]
    FlateCompressError(#[from] flate2::CompressError),
    #[error("io error: {0}")]
    IOError(#[from] std::io::Error),
}

impl PartialEq for QuasselCodecError {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::ExeededMaxFrameLength(l0), Self::ExeededMaxFrameLength(r0)) => l0 == r0,
            _ => core::mem::discriminant(self) == core::mem::discriminant(other),
        }
    }
}

/// QuasselCodec provides the base layer of frameing and compression
#[derive(Debug)]
pub struct QuasselCodec {
    builder: Builder,
    comp: Compress,
    decomp: Decompress,
    /// Persistent buffer holding decompressed but not yet framed bytes
    decompressed: BytesMut,
    /// Reusable scratch buffer for (de)compression output
    scratch: Vec<u8>,
}

impl QuasselCodec {
    /// Creates a new quassel codec with default values
    pub fn new() -> Self {
        Self {
            builder: Builder::new(),
            comp: Compress::new(Compression::default(), true),
            decomp: Decompress::new(true),
            decompressed: BytesMut::new(),
            scratch: Vec::new(),
        }
    }

    /// Creates a new quassel codec builder with default configuration
    /// values.
    pub fn builder() -> Builder {
        Builder::new()
    }

    /// Gets the maximum frame length
    pub fn max_frame_length(&self) -> usize {
        self.builder.max_frame_len
    }

    pub fn compression(&self) -> bool {
        self.builder.compression
    }

    pub fn compression_level(&self) -> Compression {
        self.builder.compression_level
    }

    /// Gets the maximum frame length
    pub fn set_max_frame_length(&mut self, val: usize) {
        self.builder.max_frame_length(val);
    }

    pub fn set_compression(&mut self, val: bool) {
        self.builder.compression(val);
    }

    pub fn set_compression_level(&mut self, val: Compression) {
        self.builder.compression_level(val);
    }

    fn decode_frame(
        buf: &mut BytesMut,
        max_frame_len: usize,
    ) -> Result<Option<BytesMut>, QuasselCodecError> {
        const HEAD_LEN: usize = 4;

        if buf.len() < HEAD_LEN {
            // Not enough data yet
            buf.reserve(HEAD_LEN - buf.len());
            return Ok(None);
        }

        let field_len = {
            let mut cur = Cursor::new(&buf[..HEAD_LEN]);

            let field_len = cur.get_uint(HEAD_LEN);

            if field_len > max_frame_len as u64 {
                return Err(QuasselCodecError::ExeededMaxFrameLength(field_len));
            }

            // The check above ensures there is no overflow
            field_len as usize
        };

        if buf.len() < HEAD_LEN + field_len {
            // Ensure that the buffer has enough space to read the incoming payload
            buf.reserve(HEAD_LEN + field_len - buf.len());
            return Ok(None);
        }

        // Strip header
        let _ = buf.split_to(HEAD_LEN);

        Ok(Some(buf.split_to(field_len)))
    }
}

impl Decoder for QuasselCodec {
    type Item = BytesMut;
    type Error = QuasselCodecError;

    fn decode(&mut self, src: &mut BytesMut) -> Result<Option<BytesMut>, Self::Error> {
        if self.builder.compression {
            // Quassel compresses the whole stream as one continuous zlib stream. Frame
            // boundaries do not align with socket read boundaries, so decompressed bytes
            // are accumulated in a persistent buffer and consumed frame by frame.
            if !src.is_empty() {
                self.scratch.clear();
                // flate2's decompress_vec only writes into the spare capacity of the
                // output vector, so make sure it has room. If it runs out, the
                // unconsumed input stays in src and is retried on the next call.
                self.scratch.reserve(4096 + src.len() * 4);
                let before_in = self.decomp.total_in();
                self.decomp
                    .decompress_vec(src, &mut self.scratch, FlushDecompress::None)?;
                let consumed = (self.decomp.total_in() - before_in) as usize;
                // Only advance the input by what the decompressor actually consumed.
                // Everything else belongs to the next call.
                src.advance(consumed);
                self.decompressed.extend_from_slice(&self.scratch);
            }

            Self::decode_frame(&mut self.decompressed, self.builder.max_frame_len)
        } else {
            Self::decode_frame(src, self.builder.max_frame_len)
        }
    }
}

impl Encoder<Vec<u8>> for QuasselCodec {
    type Error = QuasselCodecError;

    fn encode(&mut self, data: Vec<u8>, dst: &mut BytesMut) -> Result<(), Self::Error> {
        let n = data.len();

        if n > self.builder.max_frame_len {
            return Err(QuasselCodecError::ExeededMaxFrameLength(n as u64));
        }

        if self.builder.compression {
            let mut buf: Vec<u8> = Vec::with_capacity(4 + n);
            buf.put_uint(n as u64, 4);
            buf.extend_from_slice(&data);

            // compress_vec only writes into the spare capacity of the output vector,
            // so reserve room for the worst-case expansion (incompressible data).
            // Sync guarantees the frame is flushed out to the socket, matching
            // quassel's per-message Z_SYNC_FLUSH writes.
            self.scratch.clear();
            self.scratch.reserve(64 + 2 * (4 + n));
            self.comp
                .compress_vec(&buf, &mut self.scratch, FlushCompress::Sync)?;
            dst.extend_from_slice(&self.scratch);
        } else {
            dst.reserve(4 + n);
            dst.put_uint(n as u64, 4);
            dst.extend_from_slice(&data);
        }

        Ok(())
    }
}

impl Default for QuasselCodec {
    fn default() -> Self {
        Self::new()
    }
}

// ===== impl Builder =====

impl Builder {
    /// Creates a new codec builder with default configuration
    /// values.
    ///
    /// # Examples
    ///
    /// ```
    /// # use tokio::io::AsyncRead;
    /// use libquassel::frame::QuasselCodec;
    ///
    /// # fn bind_read<T: AsyncRead>(io: T) {
    /// QuasselCodec::builder()
    ///     .new_read(io);
    /// # }
    /// # pub fn main() {}
    /// ```
    pub fn new() -> Builder {
        Builder {
            compression: false,
            compression_level: Compression::default(),
            max_frame_len: 64 * 1024 * 1024,
        }
    }

    /// Enables or disables the compression
    pub fn compression(&mut self, val: bool) -> &mut Self {
        self.compression = val;
        self
    }

    /// Sets the level of compression to
    pub fn compression_level(&mut self, val: Compression) -> &mut Self {
        self.compression_level = val;
        self
    }

    /// Sets the max frame length
    ///
    /// This configuration option applies to both encoding and decoding. The
    /// default value is 67MB.
    ///
    /// When decoding, the length field read from the byte stream is checked
    /// against this setting **before** any adjustments are applied. When
    /// encoding, the length of the submitted payload is checked against this
    /// setting.
    ///
    /// When frames exceed the max length, an `io::Error` with the custom value
    /// of the `QuasselCodecError` type will be returned.
    ///
    /// # Examples
    ///
    /// ```
    /// # use tokio::io::AsyncRead;
    /// use libquassel::frame::QuasselCodec;
    ///
    /// # fn bind_read<T: AsyncRead>(io: T) {
    /// QuasselCodec::builder()
    ///     .max_frame_length(8 * 1024)
    ///     .new_read(io);
    /// # }
    /// # pub fn main() {}
    /// ```
    pub fn max_frame_length(&mut self, val: usize) -> &mut Self {
        self.max_frame_len = val;
        self
    }

    /// Create a configured `QuasselCodec`
    ///
    /// # Examples
    ///
    /// ```
    /// use libquassel::frame::QuasselCodec;
    /// # pub fn main() {
    /// QuasselCodec::builder()
    ///     .new_codec();
    /// # }
    /// ```
    pub fn new_codec(&self) -> QuasselCodec {
        QuasselCodec {
            builder: *self,
            comp: Compress::new(self.compression_level, true),
            decomp: Decompress::new(true),
            decompressed: BytesMut::new(),
            scratch: Vec::new(),
        }
    }

    /// Create a configured `FramedRead`
    ///
    /// # Examples
    ///
    /// ```
    /// # use tokio::io::AsyncRead;
    /// use libquassel::frame::QuasselCodec;
    ///
    /// # fn bind_read<T: AsyncRead>(io: T) {
    /// QuasselCodec::builder()
    ///     .new_read(io);
    /// # }
    /// # pub fn main() {}
    /// ```
    pub fn new_read<T>(&self, upstream: T) -> FramedRead<T, QuasselCodec>
    where
        T: AsyncRead,
    {
        FramedRead::new(upstream, self.new_codec())
    }

    /// Create a configured `FramedWrite`
    ///
    /// # Examples
    ///
    /// ```
    /// # use tokio::io::AsyncWrite;
    /// # use libquassel::frame::QuasselCodec;
    /// # fn write_frame<T: AsyncWrite>(io: T) {
    /// QuasselCodec::builder()
    ///     .new_write(io);
    /// # }
    /// # pub fn main() {}
    /// ```
    pub fn new_write<T>(&self, inner: T) -> FramedWrite<T, QuasselCodec>
    where
        T: AsyncWrite,
    {
        FramedWrite::new(inner, self.new_codec())
    }

    /// Create a configured `Framed`
    ///
    /// # Examples
    ///
    /// ```
    /// # use tokio::io::{AsyncRead, AsyncWrite};
    /// # use libquassel::frame::QuasselCodec;
    /// # fn write_frame<T: AsyncRead + AsyncWrite>(io: T) {
    /// # let _ =
    /// QuasselCodec::builder()
    ///     .new_framed(io);
    /// # }
    /// # pub fn main() {}
    /// ```
    pub fn new_framed<T>(&self, inner: T) -> Framed<T, QuasselCodec>
    where
        T: AsyncRead + AsyncWrite,
    {
        Framed::new(inner, self.new_codec())
    }
}
