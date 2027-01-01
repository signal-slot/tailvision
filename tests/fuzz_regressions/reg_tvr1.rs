// SPDX-License-Identifier: MIT
//! fuzz/fuzz_targets/tvr1.rs: tvr1::Parser fed in input-sized chunks; the
//! result must not depend on the chunking.

use super::support::seeds;
use crate::tvr1::{Error, MAX_BINARY_PAYLOAD, Parser, Record};

/// One run of a parser over `stream`, cut into `chunks` (sizes cycle,
/// each at least 1; empty `chunks` = one chunk). Returns the owned
/// records, the error that stopped feeding (if any) and `finish()`.
fn play(
    stream: &[u8],
    chunks: &[usize],
) -> (Vec<Record<'static>>, Option<Error>, Result<(), Error>, u64) {
    let mut p = Parser::new();
    let mut out = Vec::new();
    let mut err = None;
    let mut at = 0;
    let mut i = 0;
    'all: while at < stream.len() {
        let n = if chunks.is_empty() {
            stream.len() - at
        } else {
            chunks[i % chunks.len()].min(stream.len() - at)
        };
        i += 1;
        let mut d = &stream[at..at + n];
        at += n;
        while !d.is_empty() {
            match p.feed(d) {
                Ok((used, rec)) => {
                    assert!(used <= d.len(), "feed used {used} of {} bytes", d.len());
                    if used == 0 {
                        // No progress without a record: the parser must
                        // not ask to be called again with the same bytes.
                        assert!(rec.is_none(), "record without progress");
                        panic!("feed made no progress on {} bytes", d.len());
                    }
                    d = &d[used..];
                    if let Some(r) = rec {
                        limits(&r);
                        out.push(r.into_owned());
                    }
                }
                Err(e) => {
                    // Poisoned for good.
                    assert_eq!(p.feed(d).err(), Some(Error::Poisoned));
                    err = Some(e);
                    break 'all;
                }
            }
        }
    }
    assert_eq!(
        p.records(),
        out.len() as u64,
        "records() counts the returned records"
    );
    let fin = p.finish();
    if err.is_some() {
        assert_eq!(fin, Err(Error::Poisoned));
    }
    (out, err, fin, p.records())
}

fn limits(r: &Record<'_>) {
    match r {
        Record::Video(v) => assert!(v.data.len() <= MAX_BINARY_PAYLOAD),
        Record::Analysis(a) => {
            assert_eq!(a.luma.len(), a.width as usize * a.height as usize);
            assert!(a.luma.len() + 4 <= MAX_BINARY_PAYLOAD);
        }
        Record::Info(_) | Record::End(_) => {}
    }
}

/// Input: byte 0 mod 16 = k, the next k bytes are chunk sizes (each + 1,
/// cycling), the rest is the TVR1 stream. k = 0 feeds one chunk.
pub fn run(data: &[u8]) {
    let k = (data.first().copied().unwrap_or(0) % 16) as usize;
    let rest = data.get(1..).unwrap_or(&[]);
    let k = k.min(rest.len());
    let chunks: Vec<usize> = rest[..k].iter().map(|&b| b as usize + 1).collect();
    let stream = &rest[k..];

    let (recs, err, fin, count) = play(stream, &chunks);
    let (recs1, err1, fin1, count1) = play(stream, &[]);
    assert_eq!(recs, recs1, "records differ between chunked and whole feed");
    assert_eq!(
        err, err1,
        "feed error differs between chunked and whole feed"
    );
    assert_eq!(fin, fin1, "finish() differs between chunked and whole feed");
    assert_eq!(count, count1);

    // Order: info first and once, nothing after end, end only last.
    for (i, r) in recs.iter().enumerate() {
        match r {
            Record::Info(_) => assert_eq!(i, 0, "info record not first"),
            Record::End(_) => assert_eq!(i, recs.len() - 1, "record after end"),
            _ => assert!(i > 0, "record before info"),
        }
    }
    if fin.is_ok() {
        assert!(matches!(recs.last(), Some(Record::End(_))));
        assert!(err.is_none());
    }
}

#[test]
fn seeds_pass() {
    for (name, data) in seeds("tvr1") {
        eprintln!("seed {name}");
        run(&data);
    }
}
