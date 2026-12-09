//! 核心错误类型：`user_msg` 面向最终用户（中文），`Display` 面向日志。

use std::fmt;

#[derive(Debug)]
pub enum CoreError {
    Io(std::io::Error),
    /// 连接 / 网络层错误
    Network(String),
    /// 登录认证失败
    Auth(String),
    /// FTP 协议层错误（意外响应等）
    Ftp(String),
    /// FTP 类型 1/2（FTPS）暂不支持
    FtpTypeUnsupported(u8),
    /// 用户取消
    Cancelled,
    SizeMismatch { rel: String, expected: u64, got: u64 },
    /// 目标文件被占用，rename 失败
    FileLocked(String),
    /// 配置写入 exe 失败
    ConfigWrite(String),
    /// 进程操作失败
    Process(String),
}

impl CoreError {
    /// 面向最终用户的中文提示。
    pub fn user_msg(&self) -> String {
        match self {
            CoreError::Io(e) => format!("文件读写失败：{e}"),
            CoreError::Network(e) => format!("无法连接 FTP 服务器（{e}），请检查网络与服务器地址"),
            CoreError::Auth(e) => format!("FTP 登录失败（{e}），请检查用户名密码"),
            CoreError::Ftp(e) => format!("FTP 服务器返回错误（{e}）"),
            CoreError::FtpTypeUnsupported(t) => format!("FTP 类型 {t}（FTPS）暂不支持，请选择普通 FTP"),
            CoreError::Cancelled => "已取消更新".to_string(),
            CoreError::SizeMismatch { rel, .. } => format!("文件 {rel} 下载大小校验失败，请重试"),
            CoreError::FileLocked(rel) => format!("文件 {rel} 正在使用，请关闭相关程序后重试"),
            CoreError::ConfigWrite(e) => format!("无法写入 exe（{e}），请以管理员身份运行或检查文件权限"),
            CoreError::Process(e) => format!("进程操作失败：{e}"),
        }
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::Io(e) => write!(f, "io: {e}"),
            CoreError::Network(e) => write!(f, "network: {e}"),
            CoreError::Auth(e) => write!(f, "auth: {e}"),
            CoreError::Ftp(e) => write!(f, "ftp: {e}"),
            CoreError::FtpTypeUnsupported(t) => write!(f, "ftp type {t} unsupported"),
            CoreError::Cancelled => write!(f, "cancelled"),
            CoreError::SizeMismatch { rel, expected, got } => {
                write!(f, "size mismatch {rel}: expected {expected}, got {got}")
            }
            CoreError::FileLocked(rel) => write!(f, "file locked: {rel}"),
            CoreError::ConfigWrite(e) => write!(f, "config write: {e}"),
            CoreError::Process(e) => write!(f, "process: {e}"),
        }
    }
}

impl std::error::Error for CoreError {}

impl From<std::io::Error> for CoreError {
    fn from(e: std::io::Error) -> Self {
        CoreError::Io(e)
    }
}

impl From<suppaftp::FtpError> for CoreError {
    fn from(e: suppaftp::FtpError) -> Self {
        match e {
            suppaftp::FtpError::ConnectionError(e) => CoreError::Network(e.to_string()),
            suppaftp::FtpError::UnexpectedResponse(r) => CoreError::Ftp(format!(
                "{} {}",
                r.status.code(),
                String::from_utf8_lossy(&r.body).trim()
            )),
            other => CoreError::Ftp(other.to_string()),
        }
    }
}

impl From<serde_json::Error> for CoreError {
    fn from(e: serde_json::Error) -> Self {
        CoreError::ConfigWrite(format!("json: {e}"))
    }
}

impl From<chrono::ParseError> for CoreError {
    fn from(e: chrono::ParseError) -> Self {
        CoreError::Ftp(format!("mdtm parse: {e}"))
    }
}
