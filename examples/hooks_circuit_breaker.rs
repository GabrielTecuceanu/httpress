use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use httpress::{Benchmark, HookAction, Result};

const FAILURE_THRESHOLD: usize = 5;

#[tokio::main]
async fn main() -> Result<()> {
    println!("Benchmark with a circuit breaker using hooks\n");

    let consecutive_failures = Arc::new(AtomicUsize::new(0));
    let breaker_state = consecutive_failures.clone();
    let failure_tracker = consecutive_failures.clone();

    let results = Benchmark::builder()
        // The test server returns 500 so the example trips the breaker predictably.
        .url("http://localhost:3000/status/500")
        .concurrency(1)
        .requests(20)
        .show_progress(true)
        // Once the breaker is open, skip the remaining scheduled HTTP requests.
        .before_request(move |_ctx| {
            if breaker_state.load(Ordering::Acquire) >= FAILURE_THRESHOLD {
                HookAction::Abort
            } else {
                HookAction::Continue
            }
        })
        .after_request(move |ctx| {
            let request_failed = match ctx.status {
                Some(status) => !(200..300).contains(&status),
                None => true,
            };

            if request_failed {
                let failures = failure_tracker.fetch_add(1, Ordering::AcqRel) + 1;
                println!("Request failed ({failures}/{FAILURE_THRESHOLD} consecutive failures)");

                if failures >= FAILURE_THRESHOLD {
                    println!("Circuit breaker opened; aborting subsequent requests");
                    return HookAction::Abort;
                }
            } else {
                // A successful request closes the breaker and starts a new failure sequence.
                failure_tracker.store(0, Ordering::Release);
            }

            HookAction::Continue
        })
        .build()?
        .run()
        .await?;

    results.print();

    Ok(())
}
