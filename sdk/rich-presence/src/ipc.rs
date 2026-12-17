//! Discord's local pipes, `discord-ipc-0` to `-9`. Games try them in order and
//! use the first that answers, and Discord takes the lowest free one when it
//! starts. We only ever take `discord-ipc-0`, and only when nothing is
//! listening there.

#[cfg(unix)]
mod platform {
    use std::path::{Path, PathBuf};
    use tokio::net::{UnixListener, UnixStream};

    pub type Stream = UnixStream;

    /// Where Discord and the games put the sockets: the first of these that is set.
    pub fn directory() -> PathBuf {
        ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
            .iter()
            .find_map(|var| std::env::var_os(var).filter(|v| !v.is_empty()))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"))
    }

    pub fn path(dir: &Path, n: u8) -> PathBuf {
        dir.join(format!("discord-ipc-{n}"))
    }

    pub struct Listener {
        inner: UnixListener,
        path: PathBuf,
    }

    impl Listener {
        pub async fn accept(&mut self) -> std::io::Result<Stream> {
            self.inner.accept().await.map(|(stream, _)| stream)
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    /// `discord-ipc-0` in `dir`, unless something answers there. A socket file
    /// nobody answers on is left over from a crash and is replaced.
    pub async fn claim_in(dir: &Path) -> std::io::Result<Option<Listener>> {
        let path = path(dir, 0);
        if UnixStream::connect(&path).await.is_ok() {
            return Ok(None);
        }
        let _ = std::fs::remove_file(&path);
        let inner = UnixListener::bind(&path)?;
        Ok(Some(Listener { inner, path }))
    }

    pub async fn upstream_in(dir: PathBuf) -> Option<Stream> {
        for n in 1..=9 {
            if let Ok(stream) = UnixStream::connect(path(&dir, n)).await {
                return Some(stream);
            }
        }
        None
    }

    pub async fn claim() -> std::io::Result<Option<Listener>> {
        claim_in(&directory()).await
    }

    pub async fn upstream() -> Option<Stream> {
        upstream_in(directory()).await
    }
}

#[cfg(windows)]
mod platform {
    use tokio::net::windows::named_pipe::{
        ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
    };

    pub type Stream = NamedPipeServer;
    pub type Upstream = NamedPipeClient;

    fn name(n: u8) -> String {
        format!(r"\\?\pipe\discord-ipc-{n}")
    }

    pub struct Listener {
        next: NamedPipeServer,
    }

    impl Listener {
        pub async fn accept(&mut self) -> std::io::Result<Stream> {
            self.next.connect().await?;
            let fresh = ServerOptions::new().create(name(0))?;
            Ok(std::mem::replace(&mut self.next, fresh))
        }
    }

    /// Creating the first instance fails when another process owns the pipe.
    pub async fn claim() -> std::io::Result<Option<Listener>> {
        match ServerOptions::new()
            .first_pipe_instance(true)
            .create(name(0))
        {
            Ok(next) => Ok(Some(Listener { next })),
            Err(_) => Ok(None),
        }
    }

    pub async fn upstream() -> Option<Upstream> {
        for n in 1..=9 {
            if let Ok(client) = ClientOptions::new().open(name(n)) {
                return Some(client);
            }
        }
        None
    }
}

pub use platform::*;
