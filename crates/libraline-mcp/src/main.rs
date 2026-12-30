//! No storage handle, actor parameter, configuration writer, or TCP listener.
use std::{
    io::{self, BufRead, BufReader, IsTerminal, Read, Write},
    net::Shutdown,
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::Path,
    thread,
    time::{Duration, Instant},
};
const MAX: usize = 65536;
fn reject() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn line(input: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut data = vec![];
    if input.take((MAX + 1) as u64).read_until(b'\n', &mut data)? == 0 {
        return Ok(None);
    }
    if data.len() > MAX || data.last() != Some(&b'\n') {
        return Err(reject());
    }
    Ok(Some(data))
}
// A client may keep the pipe open without draining it. Never queue the
// next response behind a blocked write or wait on stdout during shutdown.
fn emit(frame: Vec<u8>) -> io::Result<()> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    thread::Builder::new()
        .name("ll-response".into())
        .spawn(move || {
            let mut out = io::stdout().lock();
            let _ = tx.send(out.write_all(&frame).and_then(|_| out.flush()));
        })?;
    rx.recv_timeout(Duration::from_secs(1))
        .map_err(|_| io::ErrorKind::TimedOut)?
}
fn serve(dir: &Path) -> io::Result<()> {
    use std::sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    };
    let mut socket = UnixStream::connect(dir.join("desk"))?;
    socket.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut reader = BufReader::new(socket.try_clone()?);
    let mut control = socket.try_clone()?;
    // Only this thread can block on stdin. Main observes desktop EOF in
    // every phase, including before discovery or initialize arrives.
    const ONE: u8 = 0;
    const WAIT: u8 = 1;
    const ACTIVE: u8 = 2;
    let phase = Arc::new(AtomicU8::new(ONE));
    let gate = phase.clone();
    thread::spawn(move || {
        let mut input = io::stdin().lock();
        while let Ok(Some(frame)) = line(&mut input) {
            if gate.compare_exchange(ONE, WAIT, Ordering::AcqRel, Ordering::Acquire) == Err(WAIT)
                || socket.write_all(&frame).is_err()
            {
                break;
            }
        }
        let _ = socket.shutdown(Shutdown::Both);
    });
    if reader.fill_buf()?.first() == Some(&b'{') {
        let discovery = line(&mut reader)?.ok_or_else(reject)?;
        phase.store(ONE, Ordering::Release);
        emit(discovery)?;
    }
    let mut challenge = [0; 16];
    reader.read_exact(&mut challenge)?;
    let mut host = UnixStream::connect(dir.join("host"))?;
    host.set_read_timeout(Some(Duration::from_secs(60)))?;
    host.write_all(&challenge)?;

    thread::spawn(move || {
        let mut proof = [0; 8];
        if host.read_exact(&mut proof).is_err() || control.write_all(&proof).is_err() {
            let _ = control.shutdown(Shutdown::Both);
        }
    });
    while let Some(frame) = line(&mut reader)? {
        phase.store(ACTIVE, Ordering::Release);
        emit(frame)?;
    }
    Ok(())
}
fn companion(dir: &Path) -> io::Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(reject());
    }
    let path = dir.join("host");
    let listener = UnixListener::bind(&path)?;
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let cleanup = Cleanup(path);
    listener.set_nonblocking(true)?;
    println!(
        "在独立客户端启动 libraline-mcp serve {}，然后在桌面刷新连接",
        dir.display()
    );
    let start = Instant::now();
    let mut stream = loop {
        match listener.accept() {
            Ok((s, _)) => break s,
            Err(e)
                if e.kind() == io::ErrorKind::WouldBlock
                    && dir.exists()
                    && start.elapsed() < Duration::from_secs(120) =>
            {
                thread::sleep(Duration::from_millis(50))
            }
            Err(e) => return Err(e),
        }
    };
    drop(listener);
    drop(cleanup);
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut challenge = [0; 16];
    stream.read_exact(&mut challenge)?;
    if !challenge.iter().all(u8::is_ascii_hexdigit) {
        return Err(reject());
    }
    println!(
        "仅在私密终端操作。核对桌面连接 {}，相同才输入桌面显示的 8 位确认码，不同请直接回车取消。",
        std::str::from_utf8(&challenge).unwrap()
    );
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut text = String::new();
        if io::stdin().read_line(&mut text).is_ok() {
            let _ = tx.send(text);
        }
    });
    let start = Instant::now();
    stream.set_nonblocking(true)?;
    let answer = loop {
        if start.elapsed() >= Duration::from_secs(60) {
            return Err(reject());
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(answer) => break answer,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) if matches!(stream.read(&mut [0;1]),Err(e) if e.kind()==io::ErrorKind::WouldBlock) =>
                {}
            _ => return Err(reject()),
        }
    };
    stream.set_nonblocking(false)?;
    if answer.trim().len() != 8 {
        return Err(reject());
    }
    stream.write_all(answer.trim().as_bytes())?;
    println!("请回桌面核对目标任务并预览授权。");
    Ok(())
}
fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() != 3 {
        return Err(reject());
    }
    let dir = Path::new(&args[2]);
    let meta = dir.symlink_metadata()?;
    if !dir.is_absolute() || !meta.is_dir() || meta.permissions().mode() & 0o077 != 0 {
        return Err(reject());
    }
    match args[1].to_str() {
        Some("host") => companion(dir),
        Some("serve") => serve(dir),
        _ => Err(reject()),
    }
}
