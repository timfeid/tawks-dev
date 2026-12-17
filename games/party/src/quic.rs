//! Competitive QUIC (UDP) transport for Snowdrift / Party rooms.
//!
//! Pairs a reliable bidirectional QUIC stream (auth, lobby/draft/chat, delta patches, lifecycle)
//! with **unreliable, unordered QUIC datagrams** (live 60 Hz movement/ability inputs, pings, and
//! whole snapshots) so a single dropped Wi-Fi packet never head-of-line blocks newer frames.
//!
//! Framing on the reliable stream: `[u32 big-endian length][UTF-8 JSON payload]`.
//! Framing on unreliable datagrams: raw UTF-8 JSON bytes (sent as a datagram whenever the payload
//! fits within the peer's current `max_datagram_size()`, otherwise transparently falling back to
//! the reliable stream).

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::Message;
use bytes::Bytes;
use quinn::{Endpoint, RecvStream, SendStream, ServerConfig, TransportConfig};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use sha2::{Digest, Sha256};
use tokio::sync::mpsc;
use tracing::{info, warn};

use crate::protocol::ClientMsg;
use crate::server::PartyServer;

pub const ALPN_PARTY_V1: &[u8] = b"tawks-party-v1";
const MAX_FRAME_BYTES: usize = 512 * 1024;

/// Computes the lowercase 64-char hex SHA-256 fingerprint of a DER-encoded X.509 certificate.
pub fn cert_sha256_hex(der: &[u8]) -> String {
    let digest = Sha256::digest(der);
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Builds a self-signed QUIC server configuration with datagrams enabled,
/// returning both the `ServerConfig` and the certificate's SHA-256 pin.
pub fn build_server_config() -> anyhow::Result<(ServerConfig, String)> {
    let cert = rcgen::generate_simple_self_signed(vec![
        "localhost".into(),
        "127.0.0.1".into(),
        "party.tawks.app".into(),
    ])?;
    let der_bytes = cert.serialize_der()?;
    let pin = cert_sha256_hex(&der_bytes);
    let cert_der = CertificateDer::from(der_bytes);
    let key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(cert.serialize_private_key_der()));

    let mut tls = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()?
    .with_no_client_auth()
    .with_single_cert(vec![cert_der], key_der)?;
    tls.alpn_protocols = vec![ALPN_PARTY_V1.to_vec()];

    let mut transport = TransportConfig::default();
    transport.max_idle_timeout(Some(Duration::from_secs(90).try_into()?));
    transport.keep_alive_interval(Some(Duration::from_secs(5)));
    transport.datagram_receive_buffer_size(Some(256 * 1024));
    transport.datagram_send_buffer_size(256 * 1024);

    let mut server_cfg = ServerConfig::with_crypto(Arc::new(
        quinn::crypto::rustls::QuicServerConfig::try_from(tls)?,
    ));
    server_cfg.transport_config(Arc::new(transport));
    Ok((server_cfg, pin))
}

/// Spawns the QUIC UDP accept loop for `PartyServer` and returns `(bound_addr, cert_sha256)`.
pub fn spawn_quic_listener(
    server: PartyServer,
    bind: SocketAddr,
) -> anyhow::Result<(SocketAddr, String)> {
    let (cfg, pin) = build_server_config()?;
    let endpoint = Endpoint::server(cfg, bind)?;
    let local_addr = endpoint.local_addr()?;
    info!(quic_bind = %local_addr, "party QUIC UDP listener started");

    tokio::spawn(async move {
        while let Some(incoming) = endpoint.accept().await {
            let srv = server.clone();
            tokio::spawn(async move {
                match incoming.await {
                    Ok(conn) => handle_quic_connection(srv, conn).await,
                    Err(err) => warn!(error = %err, "party QUIC handshake failed"),
                }
            });
        }
    });

    Ok((local_addr, pin))
}

/// Whether a server->client JSON message is safe & beneficial to send as an unreliable UDP datagram.
/// Only `pong` rides unreliable datagrams: full `snap` keyframes and `delta` patches stay ordered
/// on the reliable control stream so a dropped keyframe never desyncs subsequent deltas.
fn prefers_datagram(text: &str) -> bool {
    text.starts_with("{\"type\":\"pong\"")
}

async fn write_framed(send: &mut SendStream, payload: &[u8]) -> anyhow::Result<()> {
    let len = payload.len() as u32;
    send.write_all(&len.to_be_bytes()).await?;
    send.write_all(payload).await?;
    Ok(())
}

async fn read_framed(recv: &mut RecvStream) -> anyhow::Result<Option<String>> {
    let mut len_buf = [0u8; 4];
    match recv.read_exact(&mut len_buf).await {
        Ok(()) => {}
        Err(quinn::ReadExactError::FinishedEarly(0)) => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let len = u32::from_be_bytes(len_buf) as usize;
    if len == 0 || len > MAX_FRAME_BYTES {
        anyhow::bail!("invalid QUIC frame length: {len}");
    }
    let mut buf = vec![0u8; len];
    recv.read_exact(&mut buf).await?;
    Ok(Some(String::from_utf8(buf)?))
}

async fn handle_quic_connection(server: PartyServer, connection: quinn::Connection) {
    let Ok(Ok((mut ctrl_send, mut ctrl_recv))) =
        tokio::time::timeout(Duration::from_secs(10), connection.accept_bi()).await
    else {
        return;
    };

    // First message on reliable stream must be ClientMsg::Hello
    let hello_text = match tokio::time::timeout(Duration::from_secs(10), read_framed(&mut ctrl_recv))
        .await
    {
        Ok(Ok(Some(text))) => text,
        _ => return,
    };
    let (token, voice) = match serde_json::from_str::<ClientMsg>(&hello_text) {
        Ok(ClientMsg::Hello { token, voice }) => (token, voice),
        _ => return,
    };
    if voice {
        // Voice companion stays on WebSocket
        return;
    }

    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Message>();
    let Some((conn_id, room_rx)) = server.attach_transport_client(&token, out_tx).await else {
        let err_json = serde_json::json!({
            "type": "error",
            "message": "Your party pass expired. Reconnecting.",
            "code": "auth",
        })
        .to_string();
        let _ = write_framed(&mut ctrl_send, err_json.as_bytes()).await;
        let _ = ctrl_send.finish();
        return;
    };

    // Writer task: routes `pong`/`snap` over unreliable UDP datagrams when within MTU,
    // and routes everything else (welcome, room, delta, draft, errors) over the reliable stream.
    let writer_conn = connection.clone();
    let writer = tokio::spawn(async move {
        while let Some(msg) = out_rx.recv().await {
            if out_rx.len() > 600 {
                break;
            }
            if let Message::Text(text) = msg {
                let bytes = text.as_bytes();
                let max_dg = writer_conn.max_datagram_size().unwrap_or(0);
                if prefers_datagram(&text) && max_dg >= bytes.len() {
                    if writer_conn.send_datagram(Bytes::copy_from_slice(bytes)).is_ok() {
                        continue;
                    }
                }
                if write_framed(&mut ctrl_send, bytes).await.is_err() {
                    break;
                }
            }
        }
        let _ = ctrl_send.finish();
    });

    // Dual reader loop: accepts live inputs/pings from unreliable UDP datagrams AND
    // reliable messages (draft, shop, chat, resync, snapshot_mode) from the control stream.
    loop {
        let next_msg = tokio::time::timeout(Duration::from_secs(90), async {
            tokio::select! {
                dg = connection.read_datagram() => match dg {
                    Ok(bytes) => String::from_utf8(bytes.to_vec()).ok().map(Some),
                    Err(_) => Some(None),
                },
                framed = read_framed(&mut ctrl_recv) => match framed {
                    Ok(Some(text)) => Some(Some(text)),
                    _ => Some(None),
                },
            }
        })
        .await;

        match next_msg {
            Ok(Some(Some(text))) => {
                if let Ok(msg) = serde_json::from_str::<ClientMsg>(&text) {
                    if !server.dispatch_transport_msg(&room_rx, conn_id, msg) {
                        break;
                    }
                }
            }
            _ => break,
        }
    }

    server.detach_transport_client(&room_rx, conn_id);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(2)).await;
        writer.abort();
    });
}
