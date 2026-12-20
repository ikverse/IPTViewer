use std::fmt;

/// What went wrong, in a form the installer screens can turn into plain words and a next step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Nothing answers at the TV's address, or the connection dropped.
    TvNotReachable,
    /// The TV answers but refuses the developer connection: developer mode is off, was given
    /// another device's address, or the TV was not restarted after turning it on.
    TvRefused,
    /// The TV refused the app because of its signature or certificate.
    CertificateRefused,
    /// The app on the TV was signed with another certificate (for example from Tizen Studio):
    /// it has to be removed before this one can go on.
    OtherCopyInstalled,
    /// The TV refused the install for another reason (its message is in the detail).
    InstallRefused,
    /// Samsung's sign-in or certificate service said no or could not be reached.
    Samsung,
    /// The sign-in window was closed or timed out.
    SignInCancelled,
    /// The certificate's start time is still ahead of the TV's or this device's clock.
    CertificateNotYetValid,
    /// No internet connection, or a site did not answer.
    Network,
    /// The app file or a saved file is damaged.
    BadFile,
    /// Anything else.
    Other,
}

#[derive(Debug, Clone)]
pub struct Error {
    pub kind: Kind,
    /// Technical detail, for the "Details" line and logs.
    pub detail: String,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(kind: Kind, detail: impl Into<String>) -> Error {
        Error { kind, detail: detail.into() }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.detail)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        use std::io::ErrorKind as K;
        let kind = match e.kind() {
            K::ConnectionRefused => Kind::TvRefused,
            K::TimedOut | K::WouldBlock | K::ConnectionReset | K::ConnectionAborted | K::UnexpectedEof | K::BrokenPipe | K::HostUnreachable | K::NetworkUnreachable => Kind::TvNotReachable,
            _ => Kind::Other,
        };
        Error::new(kind, e.to_string())
    }
}

impl From<zip::result::ZipError> for Error {
    fn from(e: zip::result::ZipError) -> Error {
        Error::new(Kind::BadFile, e.to_string())
    }
}
