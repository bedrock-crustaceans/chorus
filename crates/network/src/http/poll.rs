use futures_lite::future::{or, yield_now};
use std::io::{Error, ErrorKind, Result};
use std::time::{Duration, Instant};

pub async fn ready<T>(mut operation: impl FnMut() -> Result<T>) -> Result<T> {
    loop {
        match operation() {
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => yield_now().await,
            result => return result,
        }
    }
}

pub async fn timeout<T, E: From<Error>>(limit: Duration, future: impl Future<Output = std::result::Result<T, E>>) -> std::result::Result<T, E> {
    let deadline = Instant::now() + limit;
    let expiry = async {
        while Instant::now() < deadline {
            yield_now().await;
        }
        Err(Error::from(ErrorKind::TimedOut).into())
    };
    or(future, expiry).await
}
