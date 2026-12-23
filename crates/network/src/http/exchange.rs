use super::poll::ready;
use bedrock::auth::HttpError;
use std::io::{Error, ErrorKind, Read, Write};
use ureq_proto::BodyMode;
use ureq_proto::client::state::{RecvBody, RecvResponse, SendRequest};
use ureq_proto::client::{Call, RecvResponseResult, SendRequestResult};
use ureq_proto::http::StatusCode;

const MAX_HEAD_SIZE: usize = 32 * 1024;
pub const MAX_BODY_SIZE: usize = 1024 * 1024;
const READ_SIZE: usize = 8 * 1024;

pub async fn exchange(stream: &mut (impl Read + Write), request: Call<SendRequest>) -> Result<Vec<u8>, HttpError> {
    let response = send(stream, request).await?;
    let mut input = Vec::new();
    let (status, body) = receive_head(stream, response, &mut input).await?;
    if !status.is_success() {
        return Err(format!("the server answered with status {status}").into());
    }
    match body {
        Some(body) => receive_body(stream, body, input).await,
        None => Ok(Vec::new()),
    }
}

async fn send(stream: &mut impl Write, mut request: Call<SendRequest>) -> Result<Call<RecvResponse>, HttpError> {
    let mut buffer = [0; READ_SIZE];
    while !request.can_proceed() {
        let length = request.write(&mut buffer)?;
        let mut unsent = &buffer[..length];
        while !unsent.is_empty() {
            let written = ready(|| stream.write(unsent)).await?;
            unsent = &unsent[written..];
        }
    }
    match request.proceed()? {
        Some(SendRequestResult::RecvResponse(response)) => Ok(response),
        _ => Err("the request did not lead to a response".into()),
    }
}

async fn receive_head(stream: &mut impl Read, mut response: Call<RecvResponse>, input: &mut Vec<u8>) -> Result<(StatusCode, Option<Call<RecvBody>>), HttpError> {
    let head = loop {
        let (consumed, head) = response.try_response(input, false)?;
        input.drain(..consumed);
        if let Some(head) = head {
            break head;
        }
        if input.len() > MAX_HEAD_SIZE {
            return Err("the response head is too large".into());
        }
        if !receive(stream, input).await? {
            return Err(Error::from(ErrorKind::UnexpectedEof).into());
        }
    };
    let body = match response.proceed() {
        Some(RecvResponseResult::RecvBody(body)) => Some(body),
        _ => None,
    };
    Ok((head.status(), body))
}

async fn receive_body(stream: &mut impl Read, mut response: Call<RecvBody>, mut input: Vec<u8>) -> Result<Vec<u8>, HttpError> {
    let until_close = matches!(response.body_mode(), BodyMode::CloseDelimited);
    let mut buffer = [0; READ_SIZE];
    let mut body = Vec::new();
    loop {
        loop {
            let (consumed, produced) = response.read(&input, &mut buffer)?;
            input.drain(..consumed);
            body.extend_from_slice(&buffer[..produced]);
            if body.len() > MAX_BODY_SIZE {
                return Err("the response body is too large".into());
            }
            if consumed == 0 && produced == 0 {
                break;
            }
        }
        if !until_close && response.can_proceed() {
            return Ok(body);
        }
        if !receive(stream, &mut input).await? {
            return if until_close { Ok(body) } else { Err(Error::from(ErrorKind::UnexpectedEof).into()) };
        }
    }
}

async fn receive(stream: &mut impl Read, input: &mut Vec<u8>) -> Result<bool, Error> {
    let mut buffer = [0; READ_SIZE];
    let length = ready(|| stream.read(&mut buffer)).await?;
    input.extend_from_slice(&buffer[..length]);
    Ok(length > 0)
}
