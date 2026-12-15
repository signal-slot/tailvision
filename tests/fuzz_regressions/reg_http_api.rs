// SPDX-License-Identifier: MIT
//! fuzz/fuzz_targets/http_api.rs: raw requests to the real binary's router,
//! `$KEY` and `$PORT` substituted.

use super::support::child::substitute;
use super::support::{Server, seeds, server};

pub fn run(srv: &mut Server, data: &[u8]) {
    let req = substitute(data, &srv.key, srv.port);
    if let Err(e) = srv.request(&req) {
        panic!("{e}");
    }
}

#[test]
fn seeds_pass() {
    let mut srv = server("reg-http-api");
    for (name, data) in seeds("http_api") {
        eprintln!("seed {name}");
        run(&mut srv, &data);
    }
}
