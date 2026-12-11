use std::fs::File;
use std::io::{BufWriter, Write};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use httpress::{Benchmark, HookAction, Result};
use serde::Serialize;

const LOG_PATH: &str = "request_log.json";

#[derive(Serialize)]
struct RequestLog {
    timestamp_unix_ms: u128,
    latency_ms: f64,
    status_code: Option<u16>,
}

struct JsonLogWriter {
    writer: BufWriter<File>,
    entries: usize,
    error: Option<std::io::Error>,
}

impl JsonLogWriter {
    fn new(path: &str) -> std::io::Result<Self> {
        let mut writer = BufWriter::new(File::create(path)?);
        writer.write_all(b"[\n")?;

        Ok(Self {
            writer,
            entries: 0,
            error: None,
        })
    }

    fn log(&mut self, entry: &RequestLog) {
        if self.error.is_some() {
            return;
        }

        let result = (|| -> std::io::Result<()> {
            if self.entries > 0 {
                self.writer.write_all(b",\n")?;
            }
            self.writer.write_all(b"  ")?;
            serde_json::to_writer(&mut self.writer, entry).map_err(std::io::Error::other)?;
            self.entries += 1;
            Ok(())
        })();

        if let Err(error) = result {
            self.error = Some(error);
        }
    }

    fn finish(&mut self) -> std::io::Result<()> {
        if let Some(error) = self.error.take() {
            return Err(error);
        }

        self.writer.write_all(b"\n]\n")?;
        self.writer.flush()
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    println!("Benchmark with JSON request logging using hooks\n");

    let logger = Arc::new(Mutex::new(JsonLogWriter::new(LOG_PATH)?));
    let hook_logger = logger.clone();

    let results = Benchmark::builder()
        .url("http://localhost:3000")
        .concurrency(10)
        .requests(100)
        .show_progress(true)
        .after_request(move |ctx| {
            let timestamp_unix_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis();

            hook_logger.lock().unwrap().log(&RequestLog {
                timestamp_unix_ms,
                latency_ms: ctx.latency.as_secs_f64() * 1_000.0,
                status_code: ctx.status,
            });

            HookAction::Continue
        })
        .build()?
        .run()
        .await?;

    results.print();

    let mut logger = logger.lock().unwrap();
    logger.finish()?;
    println!("\nWrote {} request records to {LOG_PATH}", logger.entries);

    Ok(())
}
