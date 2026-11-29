use crossbeam_channel::{Receiver, Sender, TrySendError, bounded};
use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tracing_subscriber::fmt::MakeWriter;

const FLUSH_TIMEOUT: Duration = Duration::from_secs(2);

enum Message {
    Line(Vec<u8>),
    Flush(Sender<()>),
}

#[derive(Clone)]
pub struct AsyncSink {
    sender: Sender<Message>,
    dropped: Arc<AtomicU64>,
}

impl AsyncSink {
    pub fn spawn(capacity: usize, mut sink: impl FnMut(&[u8]) + Send + 'static) -> Self {
        let (sender, receiver): (Sender<Message>, Receiver<Message>) = bounded(capacity);
        let dropped = Arc::new(AtomicU64::new(0));
        let counter = dropped.clone();
        let spawned = std::thread::Builder::new().name("log-sink".into()).spawn(move || {
            while let Ok(message) = receiver.recv() {
                match message {
                    Message::Line(bytes) => {
                        let lost = counter.swap(0, Ordering::Relaxed);
                        if lost > 0 {
                            sink(format!("{lost} log lines dropped because the log sink fell behind\n").as_bytes());
                        }
                        sink(&bytes);
                    }
                    Message::Flush(done) => {
                        let _ = done.send(());
                    }
                }
            }
        });
        if let Err(err) = spawned {
            eprintln!("failed to start the log sink thread: {err}");
        }
        Self { sender, dropped }
    }

    pub fn flush(&self) {
        let (done, wait) = bounded(1);
        if self.sender.send_timeout(Message::Flush(done), FLUSH_TIMEOUT).is_ok() {
            let _ = wait.recv_timeout(FLUSH_TIMEOUT);
        }
    }

    fn submit(&self, bytes: Vec<u8>) {
        match self.sender.try_send(Message::Line(bytes)) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                self.dropped.fetch_add(1, Ordering::Relaxed);
            }
            Err(TrySendError::Disconnected(_)) => {}
        }
    }
}

pub struct AsyncWriter {
    sink: AsyncSink,
    buffer: Vec<u8>,
}

impl Write for AsyncWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.buffer.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for AsyncWriter {
    fn drop(&mut self) {
        if !self.buffer.is_empty() {
            self.sink.submit(std::mem::take(&mut self.buffer));
        }
    }
}

impl<'a> MakeWriter<'a> for AsyncSink {
    type Writer = AsyncWriter;

    fn make_writer(&'a self) -> Self::Writer {
        AsyncWriter {
            sink: self.clone(),
            buffer: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::Instant;

    fn emit(sink: &AsyncSink, line: &str) {
        let mut writer = sink.make_writer();
        writer.write_all(line.as_bytes()).unwrap();
    }

    #[test]
    fn flush_waits_until_every_queued_line_is_written() {
        let written = Arc::new(Mutex::new(Vec::<String>::new()));
        let target = written.clone();
        let sink = AsyncSink::spawn(64, move |bytes| target.lock().unwrap().push(String::from_utf8_lossy(bytes).into_owned()));
        for index in 0..20 {
            emit(&sink, &format!("line {index}\n"));
        }
        sink.flush();
        let lines = written.lock().unwrap();
        assert_eq!(lines.len(), 20);
        assert_eq!(lines[0], "line 0\n");
        assert_eq!(lines[19], "line 19\n");
    }

    #[test]
    fn a_stalled_sink_never_blocks_the_writer_and_the_loss_is_reported() {
        let gate = Arc::new(Mutex::new(()));
        let held = gate.lock().unwrap();
        let written = Arc::new(Mutex::new(Vec::<String>::new()));
        let (target, blocker) = (written.clone(), gate.clone());
        let sink = AsyncSink::spawn(4, move |bytes| {
            drop(blocker.lock().unwrap());
            target.lock().unwrap().push(String::from_utf8_lossy(bytes).into_owned());
        });
        let started = Instant::now();
        for index in 0..1000 {
            emit(&sink, &format!("line {index}\n"));
        }
        assert!(started.elapsed() < Duration::from_millis(500));
        drop(held);
        sink.flush();
        emit(&sink, "after\n");
        sink.flush();
        let lines = written.lock().unwrap();
        assert!(lines.len() < 1000);
        assert!(lines.iter().any(|line| line.contains("log lines dropped")));
    }
}
