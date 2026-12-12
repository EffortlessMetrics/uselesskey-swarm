#![no_main]

use libfuzzer_sys::fuzz_target;

use std::sync::Arc;
use std::thread;
use uselesskey::Seed;
use uselesskey_core::Factory;

fuzz_target!(|data: &[u8]| {
    if data.len() < 34 {
        return;
    }

    let mut seed = [0u8; 32];
    seed.copy_from_slice(&data[..32]);
    let thread_count = ((data[32] % 8) + 2) as usize;
    let variant_count = ((data[33] % 4) + 1) as usize;

    let factory = Factory::deterministic(Seed::new(seed));

    // Spawn threads that concurrently call get_or_init with same and different keys
    let handles: Vec<_> = (0..thread_count)
        .map(|_t| {
            let fx = factory.clone();
            thread::spawn(move || {
                let mut results = Vec::new();
                for v in 0..variant_count {
                    let label = format!("label-{}", v);
                    let val: Arc<u64> = fx.get_or_init("fuzz", &label, b"spec", "v", |seed| {
                        let mut buf = [0u8; 8];
                        seed.fill_bytes(&mut buf);
                        u64::from_le_bytes(buf)
                    });
                    results.push((label, val));
                }
                // Each thread also re-fetches to confirm cache hit
                for (label, original) in &results {
                    let cached = fx.get_or_init("fuzz", label, b"spec", "v", |_| 0u64);
                    assert!(Arc::ptr_eq(original, &cached));
                }
                results
            })
        })
        .collect();

    let all_results: Vec<Vec<(String, Arc<u64>)>> =
        handles.into_iter().map(|h| h.join().unwrap()).collect();

    // Deterministic equality alone would also pass if every thread regenerated.
    for thread_results in &all_results[1..] {
        for ((label, expected), (_, actual)) in all_results[0].iter().zip(thread_results) {
            assert!(Arc::ptr_eq(expected, actual), "cache miss for {label}");
        }
    }
});
