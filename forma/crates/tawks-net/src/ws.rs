//! Shared WebSocket helpers ensuring BOTH plain (`ws://`) and TLS (`wss://`) streams
//! consistently configure read timeouts / nonblocking mode so outbound commands never stall.

use std::net::TcpStream;
use std::time::Duration;
use tungstenite::stream::MaybeTlsStream;

/// Configure a read timeout on either a plain TCP or NativeTls WebSocket stream.
pub fn set_read_timeout(stream: &MaybeTlsStream<TcpStream>, dur: Option<Duration>) {
    match stream {
        MaybeTlsStream::Plain(tcp) => {
            let _ = tcp.set_read_timeout(dur);
        }
        MaybeTlsStream::NativeTls(tls) => {
            let _ = tls.get_ref().set_read_timeout(dur);
        }
        _ => {}
    }
}

/// Configure nonblocking I/O on either a plain TCP or NativeTls WebSocket stream.
pub fn set_nonblocking(stream: &mut MaybeTlsStream<TcpStream>, nonblocking: bool) {
    match stream {
        MaybeTlsStream::Plain(tcp) => {
            let _ = tcp.set_nonblocking(nonblocking);
        }
        MaybeTlsStream::NativeTls(tls) => {
            let _ = tls.get_ref().set_nonblocking(nonblocking);
        }
        _ => {}
    }
}

/// Returns `true` when a tungstenite read error is simply a nonblocking/timeout poll miss.
pub fn is_would_block(err: &tungstenite::Error) -> bool {
    matches!(
        err,
        tungstenite::Error::Io(e)
            if e.kind() == std::io::ErrorKind::WouldBlock
                || e.kind() == std::io::ErrorKind::TimedOut
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    #[test]
    fn recognizes_would_block_and_timed_out_errors() {
        let wb = tungstenite::Error::Io(io::Error::new(io::ErrorKind::WouldBlock, "wb"));
        let to = tungstenite::Error::Io(io::Error::new(io::ErrorKind::TimedOut, "to"));
        let eof = tungstenite::Error::Io(io::Error::new(io::ErrorKind::UnexpectedEof, "eof"));
        assert!(is_would_block(&wb));
        assert!(is_would_block(&to));
        assert!(!is_would_block(&eof));
    }
}
