// The HTTP accept loop, in place of `axum::serve`: the same thing (HTTP/1.1,
// upgrades, `ConnectInfo<SocketAddr>` on every request, axum's accept-error
// back-off) plus read timeouts, which `axum::serve` cannot set.
//
// Without them a peer that connects and then says nothing, or stops halfway
// through its headers or body, holds its connection and file descriptor for
// ever; enough of them use up every descriptor (docs/mcp-client-check.md,
// section 4.3). Only reads from the client are timed:
// - the request head: hyper's header read timeout, which also covers a
//   kept-alive connection that sits idle between requests;
// - the request body: each next piece must arrive within the timeout.
// Responses are never timed, so an MCP SSE stream on GET /mcp or a
// minute-long `record` call stays open for as long as it runs.
//
// Plain comments, not `//!`: main.rs is include!()d by the fuzz crates.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use axum::Router;
use axum::extract::ConnectInfo;
use axum::serve::Listener;
use hyper::body::{Body, Frame, Incoming, SizeHint};
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::service::TowerToHyperService;
use tokio::net::TcpListener;
use tokio::time::Sleep;

type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Serves `router` on `listener` until the future is dropped. `read_timeout`
/// limits how long a client may take to send its request head, and how long
/// it may pause while sending a request body; the connection is then closed.
pub async fn serve(mut listener: TcpListener, router: Router, read_timeout: Duration) {
    let mut builder = http1::Builder::new();
    builder
        .timer(TokioTimer::new())
        .header_read_timeout(read_timeout);
    loop {
        // axum's accept: connection errors are skipped, others (EMFILE, ...)
        // are logged and retried after a second.
        let (stream, addr) = Listener::accept(&mut listener).await;
        let tower = TowerToHyperService::new(router.clone());
        let service = hyper::service::service_fn(move |mut req: axum::http::Request<Incoming>| {
            req.extensions_mut().insert(ConnectInfo(addr));
            let req = req.map(|body| ReadTimeoutBody::new(body, read_timeout));
            hyper::service::Service::call(&tower, req)
        });
        let conn = builder
            .serve_connection(TokioIo::new(stream), service)
            .with_upgrades();
        tokio::spawn(async move {
            if let Err(e) = conn.await {
                tracing::debug!(peer = %addr, error = %e, "connection ended");
            }
        });
    }
}

/// A request body whose every next frame must arrive within `timeout`;
/// otherwise it yields an error, the handler answers or gives up, and hyper
/// closes the connection because the body was not read to its end. The timer
/// runs only while the body is polled and has nothing ready.
pub struct ReadTimeoutBody<B> {
    inner: B,
    timeout: Duration,
    sleep: Option<Pin<Box<Sleep>>>,
}

impl<B> ReadTimeoutBody<B> {
    pub fn new(inner: B, timeout: Duration) -> Self {
        ReadTimeoutBody {
            inner,
            timeout,
            sleep: None,
        }
    }
}

impl<B> Body for ReadTimeoutBody<B>
where
    B: Body + Unpin,
    B::Error: Into<BoxError>,
{
    type Data = B::Data;
    type Error = BoxError;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let this = self.get_mut();
        match Pin::new(&mut this.inner).poll_frame(cx) {
            Poll::Ready(frame) => {
                this.sleep = None;
                Poll::Ready(frame.map(|r| r.map_err(Into::into)))
            }
            Poll::Pending => {
                let timeout = this.timeout;
                let sleep = this
                    .sleep
                    .get_or_insert_with(|| Box::pin(tokio::time::sleep(timeout)));
                match sleep.as_mut().poll(cx) {
                    Poll::Ready(()) => {
                        this.sleep = None;
                        Poll::Ready(Some(Err(Box::new(std::io::Error::new(
                            std::io::ErrorKind::TimedOut,
                            format!("request body: nothing received for {timeout:?}"),
                        )))))
                    }
                    Poll::Pending => Poll::Pending,
                }
            }
        }
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::convert::Infallible;

    /// A body that never produces anything.
    struct Stalled;

    impl Body for Stalled {
        type Data = hyper::body::Bytes;
        type Error = Infallible;
        fn poll_frame(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
        ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
            Poll::Pending
        }
    }

    #[tokio::test]
    async fn stalled_body_times_out() {
        let mut body = ReadTimeoutBody::new(Stalled, Duration::from_millis(200));
        let start = std::time::Instant::now();
        let r = std::future::poll_fn(|cx| Pin::new(&mut body).poll_frame(cx)).await;
        let err = r.expect("a frame").expect_err("a timeout");
        assert!(err.to_string().contains("nothing received"), "{err}");
        assert!(start.elapsed() >= Duration::from_millis(200));
    }

    /// A body reporting an exact size and an already-ended stream.
    struct Done;

    impl Body for Done {
        type Data = hyper::body::Bytes;
        type Error = Infallible;
        fn poll_frame(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
        ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
            Poll::Ready(None)
        }
        fn is_end_stream(&self) -> bool {
            true
        }
        fn size_hint(&self) -> SizeHint {
            SizeHint::with_exact(42)
        }
    }

    #[test]
    fn wrapper_delegates_stream_end_and_size() {
        let d = Duration::from_secs(1);
        let done = ReadTimeoutBody::new(Done, d);
        assert!(done.is_end_stream());
        assert_eq!(done.size_hint().exact(), Some(42));
        // `Stalled` keeps the trait defaults: not ended, unknown length.
        let open = ReadTimeoutBody::new(Stalled, d);
        assert!(!open.is_end_stream());
        assert_eq!(open.size_hint().exact(), None);
    }

    #[tokio::test]
    async fn serve_answers_over_a_local_socket_with_connect_info() {
        use axum::routing::post;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let router =
            Router::new().route(
                "/echo",
                post(
                    |ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>,
                     body: axum::body::Bytes| async move {
                        format!("{} {}", peer.ip(), String::from_utf8_lossy(&body))
                    },
                ),
            );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(serve(listener, router, Duration::from_secs(5)));
        let mut c = tokio::net::TcpStream::connect(addr).await.unwrap();
        c.write_all(
            b"POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
        )
        .await
        .unwrap();
        let mut out = String::new();
        c.read_to_string(&mut out).await.unwrap();
        server.abort();
        assert!(out.starts_with("HTTP/1.1 200"), "{out}");
        assert!(out.ends_with("127.0.0.1 hello"), "{out}");
    }

    #[tokio::test]
    async fn serve_closes_a_peer_that_never_finishes_its_head() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(serve(listener, Router::new(), Duration::from_millis(200)));
        let mut c = tokio::net::TcpStream::connect(addr).await.unwrap();
        c.write_all(b"GET / HTTP/1.1\r\nHost:").await.unwrap();
        let mut buf = Vec::new();
        // The server must hang up on its own; the outer timeout only keeps a
        // regression from hanging the test run.
        let r = tokio::time::timeout(Duration::from_secs(10), c.read_to_end(&mut buf)).await;
        server.abort();
        assert!(r.is_ok(), "connection was not closed by the read timeout");
    }
}
