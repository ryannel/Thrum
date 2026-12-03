//! Tool endpoint for a game that opts in to the dev link.

use std::{
    io::{self, BufRead as _, BufReader, Write as _},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    process::Command,
};

use serde_json::Value;

const ADDRESS_VARIABLE: &str = "THRUM_DEV_LINK";

/// One private loopback endpoint to hand to a launched development game.
pub struct Listener(TcpListener);

impl Listener {
    /// Reserve a loopback address before starting the game.
    ///
    /// # Errors
    /// The OS could not reserve a port.
    pub fn bind() -> io::Result<Self> {
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map(Self)
    }

    /// Give the launched game this tool's address.
    ///
    /// # Errors
    /// The listener has no usable address.
    pub fn attach(&self, command: &mut Command) -> io::Result<()> {
        command.env(ADDRESS_VARIABLE, self.address()?.to_string());
        Ok(())
    }

    /// The address assigned to the listener.
    ///
    /// # Errors
    /// The OS could not read the socket address.
    pub fn address(&self) -> io::Result<SocketAddr> {
        self.0.local_addr()
    }

    /// Wait for the development game to complete its loopback connection.
    ///
    /// # Errors
    /// The OS could not accept or configure the stream.
    pub fn accept(&self) -> io::Result<Client> {
        self.0.set_nonblocking(false)?;
        let (stream, _) = self.0.accept()?;
        Client::from_stream(stream)
    }

    /// Accept the running game's connection, if it has arrived.
    ///
    /// # Errors
    /// The OS could not accept or configure the stream.
    pub fn try_accept(&self) -> io::Result<Option<Client>> {
        self.0.set_nonblocking(true)?;
        match self.0.accept() {
            Ok((stream, _)) => Client::from_stream(stream).map(Some),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(None),
            Err(error) => Err(error),
        }
    }
}

/// A tool connection to one running game.
pub struct Client(BufReader<TcpStream>);

impl Client {
    fn from_stream(stream: TcpStream) -> io::Result<Self> {
        stream.set_nonblocking(false)?;
        stream.set_nodelay(true)?;
        Ok(Self(BufReader::new(stream)))
    }

    /// Put a development request on the link.
    ///
    /// # Errors
    /// The request could not be written.
    pub fn send(&mut self, request: &Value) -> io::Result<()> {
        writeln!(self.0.get_mut(), "{request}")
    }

    /// Read one reply or subscription event, or `None` if the game exited.
    ///
    /// # Errors
    /// The stream is broken or the reply is not JSON.
    pub fn receive(&mut self) -> io::Result<Option<Value>> {
        let mut line = Vec::new();
        if self.0.read_until(b'\n', &mut line)? == 0 {
            return Ok(None);
        }
        serde_json::from_slice(&line)
            .map(Some)
            .map_err(io::Error::other)
    }
}
