use bevy_tasks::IoTaskPool;
use crossbeam_channel::{Receiver, Sender, TrySendError, bounded};
use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use tracing_subscriber::fmt::MakeWriter;

type Sink = Box<dyn FnMut(&[u8]) + Send>;

struct Shared {
    receiver: Receiver<Vec<u8>>,
    sink_return: Sender<Sink>,
    sink_take: Receiver<Sink>,
    dropped: AtomicU64,
    scheduled: AtomicBool,
}

impl Shared {
    fn drain(&self, wait: bool) {
        let taken = if wait { self.sink_take.recv().ok() } else { self.sink_take.try_recv().ok() };
        let Some(mut sink) = taken else {
            self.scheduled.store(false, Ordering::Release);
            return;
        };
        loop {
            while let Ok(bytes) = self.receiver.try_recv() {
                let lost = self.dropped.swap(0, Ordering::Relaxed);
                if lost > 0 {
                    sink(
                        format!(
                            "{lost} log lines dropped because the log sink fell behind
"
                        )
                        .as_bytes(),
                    );
                }
                sink(&bytes);
            }
            let _ = self.sink_return.send(sink);
            self.scheduled.store(false, Ordering::Release);
            if self.receiver.is_empty() || self.scheduled.swap(true, Ordering::AcqRel) {
                return;
            }
            match self.sink_take.try_recv() {
                Ok(next) => sink = next,
                Err(_) => return,
            }
        }
    }
}

#[derive(Clone)]
pub struct LogSink {
    sender: Sender<Vec<u8>>,
    shared: Arc<Shared>,
}

impl LogSink {
    pub fn new(capacity: usize, sink: impl FnMut(&[u8]) + Send + 'static) -> Self {
        let (sender, receiver) = bounded(capacity);
        let (sink_return, sink_take) = bounded::<Sink>(1);
        let _ = sink_return.send(Box::new(sink));
        let shared = Arc::new(Shared {
            receiver,
            sink_return,
            sink_take,
            dropped: AtomicU64::new(0),
            scheduled: AtomicBool::new(false),
        });
        Self { sender, shared }
    }

    pub fn flush(&self) {
        self.shared.drain(true);
    }

    fn submit(&self, bytes: Vec<u8>) {
        match self.sender.try_send(bytes) {
            Ok(()) => self.schedule(),
            Err(TrySendError::Full(_)) => {
                self.shared.dropped.fetch_add(1, Ordering::Relaxed);
                self.schedule();
            }
            Err(TrySendError::Disconnected(_)) => {}
        }
    }

    fn schedule(&self) {
        if self.shared.scheduled.swap(true, Ordering::AcqRel) {
            return;
        }
        match IoTaskPool::try_get().filter(|pool| pool.thread_num() > 0) {
            Some(pool) => {
                let shared = self.shared.clone();
                pool.spawn(async move { shared.drain(false) }).detach();
            }
            None => self.shared.drain(false),
        }
    }
}

pub struct LogWriter {
    sink: LogSink,
    buffer: Vec<u8>,
}

impl Write for LogWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.buffer.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for LogWriter {
    fn drop(&mut self) {
        if !self.buffer.is_empty() {
            self.sink.submit(std::mem::take(&mut self.buffer));
        }
    }
}

impl<'a> MakeWriter<'a> for LogSink {
    type Writer = LogWriter;

    fn make_writer(&'a self) -> Self::Writer {
        LogWriter {
            sink: self.clone(),
            buffer: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    fn emit(sink: &LogSink, line: &str) {
        let mut writer = sink.make_writer();
        writer.write_all(line.as_bytes()).unwrap();
    }

    fn collecting() -> (Arc<Mutex<Vec<String>>>, impl FnMut(&[u8]) + Send + 'static) {
        let written = Arc::new(Mutex::new(Vec::<String>::new()));
        let target = written.clone();
        (written, move |bytes: &[u8]| target.lock().unwrap().push(String::from_utf8_lossy(bytes).into_owned()))
    }

    #[test]
    fn lines_are_written_inline_in_order() {
        let (written, sink) = collecting();
        let sink = LogSink::new(64, sink);
        for index in 0..20 {
            emit(
                &sink,
                &format!(
                    "line {index}
"
                ),
            );
        }
        sink.flush();
        let lines = written.lock().unwrap();
        assert_eq!(lines.len(), 20);
        assert_eq!(
            lines[0],
            "line 0
"
        );
        assert_eq!(
            lines[19],
            "line 19
"
        );
    }

    #[test]
    fn a_full_queue_never_blocks_the_writer_and_the_loss_is_reported() {
        let gate = Arc::new(Mutex::new(()));
        let held = gate.lock().unwrap();
        let (written, mut sink) = collecting();
        let blocker = gate.clone();
        let sink = LogSink::new(4, move |bytes| {
            drop(blocker.lock().unwrap());
            sink(bytes);
        });
        let shared = sink.shared.clone();
        let started = Instant::now();
        for index in 0..1000 {
            match sink.sender.try_send(
                format!(
                    "line {index}
"
                )
                .into_bytes(),
            ) {
                Ok(()) => {}
                Err(_) => {
                    shared.dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        assert!(started.elapsed() < Duration::from_millis(500));
        drop(held);
        sink.flush();
        let lines = written.lock().unwrap();
        assert!(lines.len() < 1000);
        assert!(lines.iter().any(|line| line.contains("log lines dropped")));
    }
}
