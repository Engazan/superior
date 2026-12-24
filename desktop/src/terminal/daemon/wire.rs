use alacritty_terminal::event::WindowSize;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpStream};
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

pub(super) const TIMEOUT: Duration = Duration::from_secs(2);
/// A live daemon listens on localhost, so the system accepts at once.
/// Windows retries a refused localhost port for about 2 s; a short limit
/// keeps start-up fast when the saved daemons ended (after a restart).
const CONNECT_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_FRAME: usize = 1024 * 1024;
type HmacSha256 = Hmac<Sha256>;

#[derive(Clone)]
pub(super) enum Frame {
    Output(Arc<[u8]>),
    Resize(WindowSize),
    Ready,
    Exit(i32),
    Input(Arc<[u8]>),
    Stop,
    Appearance(bool),
}

impl Frame {
    pub(super) fn write_to(&self, stream: &mut impl Write) -> io::Result<()> {
        let size;
        let code;
        let (tag, data): (u8, &[u8]) = match self {
            Self::Output(data) => (1, data),
            Self::Resize(dimensions) => {
                size = [
                    dimensions.num_lines.to_be_bytes(),
                    dimensions.num_cols.to_be_bytes(),
                    dimensions.cell_width.to_be_bytes(),
                    dimensions.cell_height.to_be_bytes(),
                ]
                .concat();
                (2, &size)
            }
            Self::Ready => (3, &[]),
            Self::Exit(status) => {
                code = status.to_be_bytes();
                (4, &code)
            }
            Self::Input(data) => (5, data),
            Self::Stop => (6, &[]),
            Self::Appearance(dark) => (7, if *dark { &[1] } else { &[0] }),
        };
        let mut header = [tag; 5];
        header[1..].copy_from_slice(&(data.len() as u32).to_be_bytes());
        stream.write_all(&header)?;
        stream.write_all(data)
    }

    pub(super) fn read_from(stream: &mut impl Read) -> io::Result<Self> {
        let mut header = [0; 5];
        stream.read_exact(&mut header)?;
        let len = u32::from_be_bytes(header[1..].try_into().unwrap()) as usize;
        if len > MAX_FRAME {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "terminal frame too large",
            ));
        }
        let mut data = vec![0; len];
        stream.read_exact(&mut data)?;
        match (header[0], data.as_slice()) {
            (1, _) => Ok(Self::Output(data.into())),
            (2, [a, b, c, d, e, f, g, h]) => Ok(Self::Resize(WindowSize {
                num_lines: u16::from_be_bytes([*a, *b]).clamp(1, 2000),
                num_cols: u16::from_be_bytes([*c, *d]).clamp(2, 2000),
                cell_width: u16::from_be_bytes([*e, *f]),
                cell_height: u16::from_be_bytes([*g, *h]),
            })),
            (3, []) => Ok(Self::Ready),
            (4, [a, b, c, d]) => Ok(Self::Exit(i32::from_be_bytes([*a, *b, *c, *d]))),
            (5, _) => Ok(Self::Input(data.into())),
            (6, []) => Ok(Self::Stop),
            (7, [0]) => Ok(Self::Appearance(false)),
            (7, [1]) => Ok(Self::Appearance(true)),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid terminal frame",
            )),
        }
    }

    pub(super) fn write_input(stream: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
        for chunk in bytes.chunks(MAX_FRAME) {
            Self::Input(chunk.into()).write_to(stream)?;
        }
        Ok(())
    }
}

fn proof(token: &[u8; 32], role: &[u8], first: &[u8; 16], second: &[u8; 16]) -> HmacSha256 {
    let mut mac = HmacSha256::new_from_slice(token).expect("HMAC accepts any key length");
    mac.update(b"superior-terminal-v1");
    mac.update(role);
    mac.update(first);
    mac.update(second);
    mac
}

fn verify(mac: HmacSha256, stream: &mut TcpStream) -> io::Result<()> {
    let mut tag = [0; 32];
    stream.read_exact(&mut tag)?;
    mac.verify_slice(&tag).map_err(|_| {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            "terminal authentication failed",
        )
    })
}

fn configure(stream: &TcpStream) -> io::Result<()> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))
}

pub(super) fn connect(port: u16, token: &[u8; 32]) -> io::Result<TcpStream> {
    let mut stream = TcpStream::connect_timeout(
        &SocketAddrV4::new(Ipv4Addr::LOCALHOST, port).into(),
        CONNECT_TIMEOUT,
    )?;
    configure(&stream)?;
    let client = *Uuid::new_v4().as_bytes();
    stream.write_all(&client)?;
    let mut server = [0; 16];
    stream.read_exact(&mut server)?;
    verify(proof(token, b"server", &client, &server), &mut stream)?;
    stream.write_all(
        &proof(token, b"client", &client, &server)
            .finalize()
            .into_bytes(),
    )?;
    stream.set_read_timeout(None)?;
    Ok(stream)
}

pub(super) fn authenticate(stream: &mut TcpStream, token: &[u8; 32]) -> io::Result<()> {
    configure(stream)?;
    let mut client = [0; 16];
    stream.read_exact(&mut client)?;
    let server = *Uuid::new_v4().as_bytes();
    stream.write_all(&server)?;
    stream.write_all(
        &proof(token, b"server", &client, &server)
            .finalize()
            .into_bytes(),
    )?;
    verify(proof(token, b"client", &client, &server), stream)?;
    stream.set_read_timeout(None)
}
