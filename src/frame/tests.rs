use tokio_test::assert_ready;
use tokio_test::task;
use tokio_util::codec::*;

use futures::{Stream, pin_mut};

use crate::frame::*;

macro_rules! assert_next_eq {
    ($io:ident, $expect:expr) => {{
        task::spawn(()).enter(|cx, _| {
            let res = assert_ready!($io.as_mut().poll_next(cx));
            match res {
                Some(Ok(v)) => assert_eq!(v, $expect.as_ref()),
                Some(Err(e)) => panic!("error = {:?}", e),
                None => panic!("none"),
            }
        });
    }};
}

// macro_rules! assert_next_pending {
//     ($io:ident) => {{
//         task::spawn(()).enter(|cx, _| match $io.as_mut().poll_next(cx) {
//             Ready(Some(Ok(v))) => panic!("value = {:?}", v),
//             Ready(Some(Err(e))) => panic!("error = {:?}", e),
//             Ready(None) => panic!("done"),
//             Pending => {}
//         });
//     }};
// }

// macro_rules! assert_next_err {
//     ($io:ident) => {{
//         task::spawn(()).enter(|cx, _| match $io.as_mut().poll_next(cx) {
//             Ready(Some(Ok(v))) => panic!("value = {:?}", v),
//             Ready(Some(Err(_))) => {}
//             Ready(None) => panic!("done"),
//             Pending => panic!("pending"),
//         });
//     }};
// }

macro_rules! assert_done {
    ($io:ident) => {{
        task::spawn(()).enter(|cx, _| {
            let res = assert_ready!($io.as_mut().poll_next(cx));
            match res {
                Some(Ok(v)) => panic!("value = {:?}", v),
                Some(Err(e)) => panic!("error = {:?}", e),
                None => {}
            }
        });
    }};
}

// ======================
// =====    Test    =====
// ======================

use tokio_test::io::Builder;

#[test]
fn quasselcodec_set_options() {
    use flate2::Compression;

    let mut codec = QuasselCodec::default();

    assert_eq!(codec.max_frame_length(), 64 * 1024 * 1024);
    assert!(!codec.compression());
    assert_eq!(codec.compression_level(), Compression::default());

    codec.set_max_frame_length(42);
    codec.set_compression(true);
    codec.set_compression_level(Compression::best());

    assert_eq!(codec.max_frame_length(), 42);
    assert!(codec.compression());
    assert_eq!(codec.compression_level(), Compression::best());
}

#[test]
fn quasselcodec_write_oversized() {
    use futures::sink::SinkExt;

    let mut io = Framed::new(
        Builder::new()
            .write_error(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                QuasselCodecError::InvalidFrameLength,
            ))
            .build(),
        QuasselCodec::builder().max_frame_length(5).new_codec(),
    );

    tokio_test::block_on(async move {
        let res = io.send(b"abcdefghi".to_vec()).await;
        let want = Err(QuasselCodecError::ExeededMaxFrameLength(9));

        assert_eq!(want, res);
    });
}

#[test]
fn quasselcodec_read_oversized() {
    use futures::stream::StreamExt;

    let mut io = FramedRead::new(
        Builder::new().read(b"\x00\x00\x00\x09abcdefghi").build(),
        QuasselCodec::builder().max_frame_length(5).new_codec(),
    );

    tokio_test::block_on(async move {
        let res = io.next().await.unwrap();
        let want = Err(QuasselCodecError::ExeededMaxFrameLength(9));

        assert_eq!(want, res);
    });
}

#[test]
pub fn read_single_frame() {
    let io = FramedRead::new(
        Builder::new().read(b"\x00\x00\x00\x09abcdefghi").build(),
        QuasselCodec::new(),
    );
    pin_mut!(io);

    assert_next_eq!(io, b"abcdefghi");
    assert_done!(io);
}

#[test]
pub fn read_multi_frame() {
    let mut d: Vec<u8> = vec![];
    d.extend_from_slice(b"\x00\x00\x00\x09abcdefghi");
    d.extend_from_slice(b"\x00\x00\x00\x03123");
    d.extend_from_slice(b"\x00\x00\x00\x0bhello world");

    let io = FramedRead::new(Builder::new().read(&d).build(), QuasselCodec::new());
    pin_mut!(io);

    assert_next_eq!(io, b"abcdefghi");
    assert_next_eq!(io, b"123");
    assert_next_eq!(io, b"hello world");
    assert_done!(io);
}

#[test]
pub fn read_single_frame_compressed() {
    let io = FramedRead::new(
        Builder::new()
            .read(b"\x78\x9c\x63\x60\x60\xe0\x4c\x4c\x4a\x4e\x49\x4d\x4b\xcf\xc8\x04\x00\x11\xec\x03\x97")
            .build(),
        QuasselCodec::builder().compression(true).new_codec(),
    );
    pin_mut!(io);

    assert_next_eq!(io, b"abcdefghi");
    assert_done!(io);
}

#[test]
fn write_single_frame() {
    use futures::sink::SinkExt;

    let mut io = Framed::new(
        Builder::new().write(b"\x00\x00\x00\x09abcdefghi").build(),
        QuasselCodec::new(),
    );

    tokio_test::block_on(async move {
        assert!(io.send(b"abcdefghi".to_vec()).await.is_ok());
    });
}

#[test]
fn write_multi_frame() {
    use futures::sink::SinkExt;

    let mut io = Framed::new(
        Builder::new()
            .write(b"\x00\x00\x00\x09abcdefghi")
            .write(b"\x00\x00\x00\x03123")
            .write(b"\x00\x00\x00\x0bhello world")
            .build(),
        QuasselCodec::new(),
    );

    tokio_test::block_on(async move {
        assert!(io.send(b"abcdefghi".to_vec()).await.is_ok());
        assert!(io.send(b"123".to_vec()).await.is_ok());
        assert!(io.send(b"hello world".to_vec()).await.is_ok());
    });
}

#[test]
fn write_single_frame_compressed() {
    use futures::sink::SinkExt;

    let mut io = Framed::new(
        Builder::new()
            .write(&[
                120, 156, 98, 96, 96, 224, 76, 76, 74, 78, 73, 77, 75, 207, 200, 4, 0, 0, 0, 255, 255,
            ])
            .build(),
        QuasselCodec::builder().compression(true).new_codec(),
    );

    tokio_test::block_on(async move {
        assert!(io.send(b"abcdefghi".to_vec()).await.is_ok());
    });
}

/// Build a continuous compressed stream the same way the quassel core does:
/// a single zlib stream, each frame prefixed with its 4-byte big-endian
/// uncompressed length, flushed per message. Frame boundaries do not align
/// with socket read boundaries.
fn compress_stream(frames: &[&[u8]]) -> Vec<u8> {
    use bytes::BufMut;
    use flate2::{Compress, Compression, FlushCompress};

    let mut comp = Compress::new(Compression::default(), true);
    let mut out = Vec::new();

    for frame in frames {
        let mut input: Vec<u8> = Vec::with_capacity(4 + frame.len());
        input.put_uint(frame.len() as u64, 4);
        input.extend_from_slice(frame);
        // compress_vec only writes into the spare capacity of the output vector
        out.reserve(64 + 2 * (4 + frame.len()));
        comp.compress_vec(&input, &mut out, FlushCompress::Sync)
            .unwrap();
    }

    out
}

#[test]
pub fn read_multi_frame_compressed_coalesced() {
    // Three frames arriving in a single socket read: the codec must return
    // them one per decode call without dropping any.
    let blob = compress_stream(&[b"abcdefghi", b"123", b"hello world"]);

    let io = FramedRead::new(
        Builder::new().read(&blob).build(),
        QuasselCodec::builder().compression(true).new_codec(),
    );
    pin_mut!(io);

    assert_next_eq!(io, b"abcdefghi");
    assert_next_eq!(io, b"123");
    assert_next_eq!(io, b"hello world");
    assert_done!(io);
}

#[test]
pub fn read_multi_frame_compressed_split() {
    // The same stream, but every possible split into two socket reads must
    // still yield all frames.
    let blob = compress_stream(&[b"abcdefghi", b"123", b"hello world"]);

    for split in 1..blob.len() {
        let io = FramedRead::new(
            Builder::new()
                .read(&blob[..split])
                .read(&blob[split..])
                .build(),
            QuasselCodec::builder().compression(true).new_codec(),
        );
        pin_mut!(io);

        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            assert_next_eq!(io, b"abcdefghi");
            assert_next_eq!(io, b"123");
            assert_next_eq!(io, b"hello world");
            assert_done!(io);
        }));
        assert!(res.is_ok(), "stream split at byte {} failed", split);
    }
}

#[test]
pub fn read_compressed_stream_byte_by_byte() {
    let frames: Vec<Vec<u8>> = (0..20u32)
        .map(|i| (0..(1 + i * 37)).map(|j| ((i * 7 + j) % 251) as u8).collect())
        .collect();
    let refs: Vec<&[u8]> = frames.iter().map(Vec::as_slice).collect();
    let blob = compress_stream(&refs);

    let mut builder = Builder::new();
    for byte in blob.chunks(1) {
        builder.read(byte);
    }

    let io = FramedRead::new(
        builder.build(),
        QuasselCodec::builder().compression(true).new_codec(),
    );
    pin_mut!(io);

    for frame in &frames {
        assert_next_eq!(io, &frame[..]);
    }
    assert_done!(io);
}

#[test]
pub fn read_compressed_stream_random_chunks() {
    let frames: Vec<Vec<u8>> = (0..50u32)
        .map(|i| (0..(1 + i * 13)).map(|j| ((i * 11 + j * 3) % 251) as u8).collect())
        .collect();
    let refs: Vec<&[u8]> = frames.iter().map(Vec::as_slice).collect();
    let blob = compress_stream(&refs);

    // Deterministic pseudo-random chunk sizes to feed the stream in
    let mut builder = Builder::new();
    let (mut pos, mut size, mut i) = (0usize, 3usize, 0usize);
    while pos < blob.len() {
        let end = std::cmp::min(pos + size, blob.len());
        builder.read(&blob[pos..end]);
        pos = end;
        i += 1;
        size = 1 + (size * 7 + i * 13) % 97;
    }

    let io = FramedRead::new(
        builder.build(),
        QuasselCodec::builder().compression(true).new_codec(),
    );
    pin_mut!(io);

    for frame in &frames {
        assert_next_eq!(io, &frame[..]);
    }
    assert_done!(io);
}
