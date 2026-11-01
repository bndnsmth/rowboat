//! Newline-delimited SDK framing, bounded input, and fail-closed output deadlines.
use rmcp::{
    RoleServer,
    service::{RxJsonRpcMessage, TxJsonRpcMessage},
    transport::{Transport, async_rw::AsyncRwTransport},
};
use std::{
    io,
    pin::Pin,
    task::{Context, Poll},
    time::Duration,
};
use tokio::io::AsyncWrite;
use tokio_util::sync::CancellationToken;

const OUTPUT_STALL: Duration = Duration::from_secs(5);

/// Guard the actual writer, not just Transport::send: the SDK also sends
/// Invalid Request responses from receive(). Keep one deadline through all
/// partial writes until flush finishes so dropping/re-polling receive cannot
/// reset the timer or append another message after a stalled partial frame.
struct DeadlineWriter<W> {
    inner: W,
    timeout: Duration,
    deadline: Option<Pin<Box<tokio::time::Sleep>>>,
    shutdown: CancellationToken,
}
impl<W> DeadlineWriter<W> {
    fn new(inner: W, shutdown: CancellationToken, timeout: Duration) -> Self {
        Self {
            inner,
            shutdown,
            timeout,
            deadline: None,
        }
    }
    fn check(&mut self, cx: &mut Context<'_>) -> io::Result<()> {
        if self.shutdown.is_cancelled() {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "MCP transport closed",
            ));
        }
        let timer = self
            .deadline
            .get_or_insert_with(|| Box::pin(tokio::time::sleep(self.timeout)));
        if timer.as_mut().poll(cx).is_ready() {
            self.shutdown.cancel();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "MCP output stalled",
            ));
        }
        Ok(())
    }
    fn observe<T>(&self, result: Poll<io::Result<T>>) -> Poll<io::Result<T>> {
        if matches!(&result, Poll::Ready(Err(_))) {
            self.shutdown.cancel();
        }
        result
    }
}
impl<W: AsyncWrite + Unpin> AsyncWrite for DeadlineWriter<W> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.check(cx)?;
        let result = Pin::new(&mut self.inner).poll_write(cx, bytes);
        self.observe(result)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.check(cx)?;
        let result = Pin::new(&mut self.inner).poll_flush(cx);
        if matches!(&result, Poll::Ready(Ok(()))) {
            self.deadline = None;
        }
        self.observe(result)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.check(cx)?;
        let result = Pin::new(&mut self.inner).poll_shutdown(cx);
        self.observe(result)
    }
}

pub(super) struct Stdio {
    inner: AsyncRwTransport<RoleServer, tokio::io::Stdin, DeadlineWriter<tokio::io::Stdout>>,
    shutdown: CancellationToken,
}
impl Stdio {
    pub fn new(shutdown: CancellationToken) -> Self {
        Self {
            inner: AsyncRwTransport::new(
                tokio::io::stdin(),
                DeadlineWriter::new(tokio::io::stdout(), shutdown.clone(), OUTPUT_STALL),
            )
            .with_max_line_length(super::REQUEST_BYTES),
            shutdown,
        }
    }
}
impl Transport<RoleServer> for Stdio {
    type Error = io::Error;
    fn send(
        &mut self,
        item: TxJsonRpcMessage<RoleServer>,
    ) -> impl Future<Output = io::Result<()>> + Send + 'static {
        let future = self.inner.send(item);
        let shutdown = self.shutdown.clone();
        async move {
            let result = tokio::select! {
                biased;
                _ = shutdown.cancelled() => Err(io::Error::other("MCP transport closed")),
                result = tokio::time::timeout(OUTPUT_STALL, future) => result.unwrap_or_else(|_| Err(io::Error::new(io::ErrorKind::TimedOut, "MCP output stalled"))),
            };
            if result.is_err() {
                shutdown.cancel();
            }
            result
        }
    }
    async fn receive(&mut self) -> Option<RxJsonRpcMessage<RoleServer>> {
        tokio::select! {
            biased;
            _ = self.shutdown.cancelled() => None,
            item = self.inner.receive() => item,
        }
    }
    async fn close(&mut self) -> io::Result<()> {
        self.shutdown.cancel();
        tokio::time::timeout(Duration::from_secs(1), self.inner.close())
            .await
            .unwrap_or_else(|_| {
                Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "MCP output close timed out",
                ))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;

    #[tokio::test]
    async fn sdk_receive_protocol_errors_cannot_bypass_the_writer_deadline() {
        let (mut input, reader) = tokio::io::duplex(1024);
        let (writer, _unread_output) = tokio::io::duplex(1);
        let shutdown = CancellationToken::new();
        let mut transport = AsyncRwTransport::<RoleServer, _, _>::new(
            reader,
            DeadlineWriter::new(writer, shutdown.clone(), Duration::from_millis(20)),
        );
        input
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":{},\"method\":123}\n")
            .await
            .unwrap();
        assert!(
            tokio::time::timeout(Duration::from_secs(1), transport.receive())
                .await
                .unwrap()
                .is_none()
        );
        assert!(shutdown.is_cancelled());
    }
}
