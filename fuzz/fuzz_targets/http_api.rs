// SPDX-License-Identifier: MIT
//! Arbitrary raw HTTP requests to the real binary's router on loopback (see
//! src/child.rs). The input is the request as sent, after two
//! substitutions: `$KEY` becomes the server's access key and `$PORT` its
//! port. The seeds hold one request per route of src/main.rs. Fails when
//! the server exits, panics or stops answering.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tailvision_fuzz::child::substitute;
use tailvision_fuzz::with_server;

fuzz_target!(|data: &[u8]| {
    with_server(|srv| {
        let req = substitute(data, &srv.key, srv.port);
        if let Err(e) = srv.request(&req) {
            panic!("{e}");
        }
    });
});
