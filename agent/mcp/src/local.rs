//! The app owns consent, storage and a fresh session for each connection (LLP 1213.002).
use crate::{McpSession, OperationHost};
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, ErrorKind, Read, Write};
use std::os::unix::{
    fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt},
    net::{UnixListener, UnixStream},
};
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};

/// One local client at a time. Drop on the store worker to close the socket and join the session.
pub struct LocalMcp {
    stop: UnixStream,
    worker: Option<JoinHandle<()>>,
}

impl LocalMcp {
    /// Pass the library path from the Mac store's `open`. Return a new session only
    /// with the user's consent. The caller could be any process in this account.
    /// The callback runs on the listener thread and must finish independently of the store.
    pub fn bind<H: OperationHost>(
        library: &Path,
        mut authorize: impl FnMut() -> Option<McpSession<H>> + Send + 'static,
    ) -> io::Result<Self> {
        let endpoint = Endpoint::bind(library)?;
        let (stop, cancel) = UnixStream::pair()?;
        let worker = thread::Builder::new()
            .name("exact-mcp".into())
            .spawn(move || {
                while ready(&endpoint.listener, PollFlags::IN, &cancel, None).is_ok() {
                    let peer = match endpoint.listener.accept() {
                        Ok((peer, _)) => peer,
                        Err(e) if transient(e.kind()) => continue,
                        Err(e) => {
                            eprintln!("exact-mcp: accept failed: {e}");
                            break;
                        }
                    };
                    let channel = Channel {
                        peer,
                        cancel: &cancel,
                    };
                    // A disconnect or stalled client ends only its own session.
                    if let Some(mut session) = authorize() {
                        let _ = channel.serve(&mut session);
                    }
                }
            })?;
        Ok(Self {
            stop,
            worker: Some(worker),
        })
    }
}

impl Drop for LocalMcp {
    fn drop(&mut self) {
        let _ = self.stop.shutdown(std::net::Shutdown::Both);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct Endpoint {
    listener: UnixListener,
    path: PathBuf,
    inode: u64,
    _lease: File,
}

impl Endpoint {
    fn bind(library: &Path) -> io::Result<Self> {
        if !library.is_absolute() || library.file_name().is_none() {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "pass the store's absolute library path",
            ));
        }
        let dir = library.with_file_name("mcp");
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)?;
        let metadata = dir.symlink_metadata()?;
        if !metadata.is_dir()
            || metadata.mode() & 0o077 != 0
            || metadata.uid() != rustix::process::geteuid().as_raw()
        {
            return Err(io::Error::new(
                ErrorKind::PermissionDenied,
                "use a private mcp directory owned by this account",
            ));
        }
        // Only the lease holder may replace a socket left by a crashed app.
        let lease = File::open(&dir)?;
        lease.try_lock()?;
        let path = dir.join("stdio");
        if let Ok(old) = path.symlink_metadata() {
            if !old.file_type().is_socket() {
                return Err(io::Error::new(
                    ErrorKind::AlreadyExists,
                    "move the file at mcp/stdio",
                ));
            }
            fs::remove_file(&path)?;
        }
        let listener = UnixListener::bind(&path)?;
        let inode = path.symlink_metadata()?.ino();
        let endpoint = Self {
            listener,
            path,
            inode,
            _lease: lease,
        };
        fs::set_permissions(&endpoint.path, fs::Permissions::from_mode(0o600))?;
        endpoint.listener.set_nonblocking(true)?;
        Ok(endpoint)
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        if self
            .path
            .symlink_metadata()
            .is_ok_and(|m| m.ino() == self.inode)
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn transient(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::Interrupted | ErrorKind::WouldBlock | ErrorKind::ConnectionAborted
    )
}

fn ready(
    fd: &impl std::os::fd::AsFd,
    events: PollFlags,
    cancel: &UnixStream,
    timeout: Option<&Timespec>,
) -> io::Result<()> {
    let mut fds = [PollFd::new(fd, events), PollFd::new(cancel, PollFlags::IN)];
    if rustix::io::retry_on_intr(|| poll(&mut fds, timeout))? == 0 {
        return Err(ErrorKind::TimedOut.into());
    }
    if !fds[1].revents().is_empty() {
        return Err(ErrorKind::ConnectionAborted.into());
    }
    Ok(())
}

struct Channel<'a> {
    peer: UnixStream,
    cancel: &'a UnixStream,
}

impl Channel<'_> {
    fn serve(&self, session: &mut McpSession<impl OperationHost>) -> io::Result<()> {
        self.peer.set_nonblocking(true)?;
        // The helper waits for this empty line before forwarding any client data.
        let mut writer = BufWriter::new(self);
        writer.write_all(b"\n")?;
        writer.flush()?;
        session.serve_stdio(BufReader::new(self), writer)
    }

    fn transfer(
        &self,
        events: PollFlags,
        mut action: impl FnMut(&UnixStream) -> io::Result<usize>,
    ) -> io::Result<usize> {
        let idle = Timespec {
            tv_sec: 300,
            tv_nsec: 0,
        };
        loop {
            ready(&self.peer, events, self.cancel, Some(&idle))?;
            match action(&self.peer) {
                Err(e) if e.kind() == ErrorKind::WouldBlock => continue,
                result => return result,
            }
        }
    }
}

impl Read for &Channel<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.transfer(PollFlags::IN, |mut peer| peer.read(buf))
    }
}

impl Write for &Channel<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.transfer(PollFlags::OUT, |mut peer| peer.write(buf))
    }

    fn flush(&mut self) -> io::Result<()> {
        (&self.peer).flush()
    }
}
