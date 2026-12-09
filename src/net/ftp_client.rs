//! FTP 客户端封装：连接（含超时）、登录、二进制模式。

use crate::core::error::CoreError;
use crate::embedded::config::FtpCfg;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;
use suppaftp::types::FileType;
use suppaftp::FtpStream;

pub struct Ftp(pub FtpStream);

impl Ftp {
    pub fn connect(c: &FtpCfg) -> Result<Self, CoreError> {
        if c.ftp_type != 0 {
            return Err(CoreError::FtpTypeUnsupported(c.ftp_type));
        }
        let addr: SocketAddr = (c.host.as_str(), c.port)
            .to_socket_addrs()
            .map_err(|e| CoreError::Network(format!("解析地址 {host} 失败: {e}", host = c.host)))?
            .next()
            .ok_or_else(|| CoreError::Network(format!("无法解析服务器地址 {}", c.host)))?;

        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(15))
            .map_err(|e| CoreError::Network(format!("连接 {addr} 失败: {e}", addr = addr)))?;
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .map_err(CoreError::Io)?;
        stream
            .set_write_timeout(Some(Duration::from_secs(60)))
            .map_err(CoreError::Io)?;

        let mut s = FtpStream::connect_with_stream(stream)
            .map_err(|e| CoreError::Network(e.to_string()))?;
        if !c.user.is_empty() {
            s.login(&c.user, &c.password)
                .map_err(|e| CoreError::Auth(e.to_string()))?;
        }
        s.transfer_type(FileType::Binary)
            .map_err(|e| CoreError::Ftp(e.to_string()))?;
        Ok(Self(s))
    }

    pub fn cwd(&mut self, path: &str) -> Result<(), CoreError> {
        self.0.cwd(path).map_err(CoreError::from)
    }

    pub fn cdup(&mut self) -> Result<(), CoreError> {
        self.0.cdup().map_err(CoreError::from)
    }

    pub fn raw_list(&mut self, path: Option<&str>) -> Result<Vec<String>, CoreError> {
        self.0.list(path).map_err(CoreError::from)
    }

    pub fn quit(&mut self) {
        let _ = self.0.quit();
    }
}
